import { KNOWN_COMMANDS, PACKET_BODY_SIZE, PACKET_SIZE } from './constants';

/** Sum of the first 31 bytes, modulo 256: the keyboard's packet checksum. */
export function checksum(packet: Uint8Array, offset = 0): number {
  let sum = 0;
  for (let i = 0; i < PACKET_BODY_SIZE; i++) sum += packet[offset + i]!;
  return sum & 0xff;
}

/**
 * Build one 32-byte packet: body, zero padding, checksum.
 * @throws RangeError if the body does not fit.
 */
export function pkt(body: ArrayLike<number>): Uint8Array {
  if (body.length > PACKET_BODY_SIZE) {
    throw new RangeError(`packet body is ${body.length} bytes, max ${PACKET_BODY_SIZE}`);
  }
  const out = new Uint8Array(PACKET_SIZE);
  out.set(body);
  out[PACKET_BODY_SIZE] = checksum(out);
  return out;
}

const isPlausible = (buf: Uint8Array, offset: number): boolean =>
  checksum(buf, offset) === buf[offset + PACKET_BODY_SIZE] && KNOWN_COMMANDS.has(buf[offset]!);

/**
 * Cuts a byte stream into 32-byte packets.
 *
 * The stream normally stays aligned, because the keyboard sends whole packets. If the checksum of a packet
 * fails (the port was opened mid-packet, or bytes were lost), the reader slides forward one byte at a time
 * until it finds a position with a valid checksum and a known command, and counts the event in `desyncs`.
 * A sum checksum is weak, so callers must not trust a single packet after a desync: see `Host`, which only
 * talks to the keyboard after several consistent heartbeats.
 */
export class PacketReader {
  private buf = new Uint8Array(0);
  /** How many times the stream had to be realigned. */
  desyncs = 0;
  /** Bytes thrown away while realigning. */
  dropped = 0;

  push(data: Uint8Array): Uint8Array[] {
    const merged = new Uint8Array(this.buf.length + data.length);
    merged.set(this.buf);
    merged.set(data, this.buf.length);
    const packets: Uint8Array[] = [];
    let pos = 0;
    let searching = false;
    while (merged.length - pos >= PACKET_SIZE) {
      if (isPlausible(merged, pos)) {
        packets.push(merged.slice(pos, pos + PACKET_SIZE));
        pos += PACKET_SIZE;
        searching = false;
      } else {
        if (!searching) this.desyncs++;
        searching = true;
        pos++;
        this.dropped++;
      }
    }
    this.buf = merged.slice(pos);
    return packets;
  }

  reset(): void {
    this.buf = new Uint8Array(0);
  }
}

export const toHex = (bytes: Uint8Array): string =>
  Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join(' ');
