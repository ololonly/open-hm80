import { USB_PRODUCT_ID, USB_VENDOR_ID } from '../protocol/constants';

const HM80_FILTER: SerialPortFilter = { usbVendorId: USB_VENDOR_ID, usbProductId: USB_PRODUCT_ID };

export const serialSupported = (): boolean => typeof navigator !== 'undefined' && 'serial' in navigator;

const isHm80 = (port: SerialPort): boolean => {
  const info = port.getInfo();
  return info.usbVendorId === USB_VENDOR_ID && info.usbProductId === USB_PRODUCT_ID;
};

/** Show the browser's port picker, limited to the HM80. Must be called from a user gesture. */
export const requestHm80Port = (): Promise<SerialPort> => navigator.serial.requestPort({ filters: [HM80_FILTER] });

/** An HM80 port the user already granted to this origin, if one is plugged in. */
export async function findGrantedHm80Port(): Promise<SerialPort | null> {
  const ports = await navigator.serial.getPorts();
  return ports.find(isHm80) ?? null;
}

export interface TransportHandlers {
  onData(chunk: Uint8Array): void;
  /** Called once when the port is gone, whether closed by us or lost. */
  onClose(error: Error | null): void;
}

/**
 * One open serial connection to the keyboard: a read loop that hands over raw chunks, and ordered writes.
 * The port is a USB CDC-ACM device, so the baud rate is ignored by the device; the value only satisfies the API.
 */
export class SerialTransport {
  private reader: ReadableStreamDefaultReader<Uint8Array> | null = null;
  private writer: WritableStreamDefaultWriter<Uint8Array> | null = null;
  private writes: Promise<void> = Promise.resolve();
  private closing = false;
  private closed = false;

  private constructor(
    private readonly port: SerialPort,
    private readonly handlers: TransportHandlers,
  ) {}

  /** @throws DOMException if the port is busy (for example, the official HM Driver has it open). */
  static async open(port: SerialPort, handlers: TransportHandlers): Promise<SerialTransport> {
    await port.open({ baudRate: 115200, bufferSize: 4096 });
    try {
      // The Linux tty layer raises DTR on open and the reference driver relies on it; make it explicit here.
      await port.setSignals({ dataTerminalReady: true, requestToSend: true });
    } catch {
      // Not every CDC device implements the control lines; the data channel works regardless.
    }
    const transport = new SerialTransport(port, handlers);
    transport.writer = port.writable!.getWriter();
    void transport.readLoop();
    return transport;
  }

  private async readLoop(): Promise<void> {
    let failure: Error | null = null;
    // A fatal error (device unplugged) leaves `readable` null. After a recoverable one (a buffer overrun,
    // say) the port offers a fresh stream, so the loop takes a new reader and carries on.
    while (!this.closing && this.port.readable) {
      this.reader = this.port.readable.getReader();
      try {
        for (;;) {
          const { value, done } = await this.reader.read();
          if (done) break;
          if (value?.length) this.handlers.onData(value);
        }
      } catch (e) {
        failure = e instanceof Error ? e : new Error(String(e));
      } finally {
        this.reader.releaseLock();
        this.reader = null;
      }
    }
    await this.teardown(this.closing ? null : (failure ?? new Error('The keyboard stopped responding.')));
  }

  /** Queue packets for writing, in order. Errors surface through onClose. */
  write(packets: readonly Uint8Array[]): void {
    if (this.closing || !this.writer || packets.length === 0) return;
    const data = new Uint8Array(packets.reduce((n, p) => n + p.length, 0));
    let offset = 0;
    for (const p of packets) {
      data.set(p, offset);
      offset += p.length;
    }
    const writer = this.writer;
    this.writes = this.writes.then(() => writer.write(data)).catch(() => undefined);
  }

  async close(): Promise<void> {
    if (this.closing) return;
    this.closing = true;
    await this.reader?.cancel().catch(() => undefined);
  }

  private async teardown(error: Error | null): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.closing = true;
    try {
      // Do not wait forever for a write to a device that is no longer there.
      await Promise.race([this.writes, new Promise((resolve) => setTimeout(resolve, 500))]);
      this.writer?.releaseLock();
      await this.port.close();
    } catch {
      // The device is already gone.
    }
    this.handlers.onClose(error);
  }
}
