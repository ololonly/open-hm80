// Simulated HM80 behind a fake navigator.serial, for an end-to-end check of the app without hardware.
(() => {
  const FACTORY_CRCS = __FACTORY_CRCS__;
  const LIGHTING = __LIGHTING__;
  const GLOBALS = __GLOBALS__;
  const pkt = (body) => {
    const b = new Uint8Array(32);
    b.set(body);
    b[31] = b.slice(0, 31).reduce((a, v) => a + v, 0) & 0xff;
    return b;
  };
  const stats = { hellos: 0, mismatches: 0, pulls: 0, lightingWrites: 0, globalsWrites: 0, writes: 0, lastLighting: null, records: {} };
  window.__kb = stats;
  class FakePort {
    fw = [2, 5, 7];
    crcs = [...FACTORY_CRCS];
    queue = [];
    pushedState = false;
    t = 0;
    getInfo() { return { usbVendorId: 0xc019, usbProductId: 0x1234 }; }
    async open() {
      const self = this;
      this.readable = new ReadableStream({
        start(c) { self.ctrl = c; self.timer = setInterval(() => self.tick(), 30); },
        cancel() { clearInterval(self.timer); },
      });
      this.writable = new WritableStream({ write(chunk) { self.onWrite(chunk); } });
    }
    async setSignals() {}
    async close() { clearInterval(this.timer); }
    send(p) {
      // Split some packets across chunks to exercise the framing.
      if (this.t % 3 === 0) { this.ctrl.enqueue(p.slice(0, 11)); this.ctrl.enqueue(p.slice(11)); }
      else this.ctrl.enqueue(p);
    }
    tick() {
      this.t++;
      const hb = new Uint8Array(31);
      hb[0] = 0x01; hb.set([0x6d, 0x31, 0x34, 0x61], 1); hb.set(this.fw, 6);
      const depth = Math.round(1650 + 1500 * Math.sin(this.t / 6));
      hb[10] = window.__kbPress ? 47 : 0xff; hb[11] = depth > 2000 ? 1 : 0;
      new DataView(hb.buffer).setInt16(12, depth, true);
      new DataView(hb.buffer).setInt16(14, 900, true);
      new DataView(hb.buffer).setInt16(16, 3100, true);
      this.send(pkt(hb));
      const next = this.queue.shift();
      if (next) this.send(next);
    }
    onWrite(chunk) {
      stats.writes++;
      for (let o = 0; o + 32 <= chunk.length; o += 32) {
        const p = chunk.slice(o, o + 32);
        if (p[0] === 0x01) {
          stats.hellos++;
          if (p[1] !== this.fw[0] || p[2] !== this.fw[1] || p[3] !== this.fw[2]) {
            stats.mismatches++;
            this.queue.push(pkt([0x14, 0x6d, 0x31, 0x34, 0x61]));
            continue;
          }
          if (!this.pushedState) {
            this.pushedState = true;
            LIGHTING.forEach((s, i) => this.queue.push(pkt([0x16, i, ...s])));
            this.queue.push(pkt([0x17, ...GLOBALS]));
          }
          const view = new DataView(p.buffer, p.byteOffset);
          for (let layer = 0; layer < 6; layer++) {
            const crc = view.getUint32(4 + layer * 4, true);
            if (crc !== this.crcs[layer] && !this.queue.some((q) => q[0] === 0x18 && q[1] === layer)) {
              this.crcs[layer] = crc;
              for (let k = 0; k < 84; k++) this.queue.push(pkt([0x18, layer, k]));
            }
          }
        } else if (p[0] === 0x18) {
          stats.pulls++;
          stats.records[`${p[1]}:${p[2]}`] = Array.from(p.slice(3, 21));
        } else if (p[0] === 0x16) {
          stats.lightingWrites++;
          stats.lastLighting = Array.from(p.slice(1, 7));
        } else if (p[0] === 0x17) stats.globalsWrites++;
      }
    }
  }
  const port = new FakePort();
  window.__port = port;
  const serial = new EventTarget();
  serial.requestPort = async () => port;
  serial.getPorts = async () => [];
  Object.defineProperty(navigator, 'serial', { value: serial, configurable: true });
})();
