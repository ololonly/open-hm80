/**
 * HM80 (SikaKeyb / HEMU, model "m14a") protocol constants.
 *
 * Derived from the reverse-engineered reference implementation HM80Driver by bvlthvzvr (MIT):
 * https://github.com/bvlthvzvr/HM80Driver
 */

export const USB_VENDOR_ID = 0xc019;
export const USB_PRODUCT_ID = 0x1234;

/** The only model this app talks to, as the keyboard reports it in every heartbeat. */
export const MODEL = 'm14a';

export const PACKET_SIZE = 32;
export const PACKET_BODY_SIZE = PACKET_SIZE - 1;

export const LAYERS = 6;
/** Per-layer record slots in the host state struct. Only the first {@link NKEYS} are real keys. */
export const SLOTS = 110;
/** Bytes in one per-key record. */
export const RECORD_SIZE = 18;
export const NKEYS = 84;
/** The layer the keyboard is on while Fn is held. */
export const FN_LAYER = LAYERS - 1;

/** Size of the host state struct stored (qCompress'd) in .hmc files. */
export const PROFILE_SIZE = 0xbdf4;
export const OFF_NAMES = 0x16;
export const NAME_LEN = 0x3d;
export const OFF_GLOBALS = 0x137d;
export const OFF_LIGHTING = 0x1392;
export const OFF_KEYS = 0x13b0;
export const GLOBALS_SIZE = 21;
export const LIGHTING_SIZE = 5;

/** Packet commands, named by what they carry. */
export const Cmd = {
  /** Keyboard -> host heartbeat (~33 Hz); host -> keyboard hello with version and per-layer CRCs. */
  Heartbeat: 0x01,
  /** Keyboard asks for a firmware image. This app never answers it. */
  FirmwareRequest: 0x14,
  /** Keyboard asks for a firmware chunk. This app never answers it. */
  FirmwareChunk: 0x15,
  /** Per-layer lighting struct, pushed by the keyboard on connect and written back by the host. */
  Lighting: 0x16,
  /** Global settings block, pushed by the keyboard on connect and written back by the host. */
  Globals: 0x17,
  /** Keyboard pulls one per-key record whose layer CRC differs from the host's. */
  PullRecord: 0x18,
  /** Calibration table. */
  Calibration: 0x19,
  /** Screen image upload. */
  Screen: 0x1d,
} as const;

export const KNOWN_COMMANDS: ReadonlySet<number> = new Set(Object.values(Cmd));

export type FirmwareVersion = readonly [number, number, number];

/**
 * Firmware versions the reference implementation was verified against on real hardware
 * (2.5.4 and 2.5.6 differ from their neighbours only in the version digits).
 */
export const KNOWN_FIRMWARE: readonly FirmwareVersion[] = [
  [2, 5, 3],
  [2, 5, 4],
  [2, 5, 5],
  [2, 5, 6],
  [2, 5, 7],
  [2, 5, 9],
];

/** A build the reference author found broken: no key presses registered, lighting effects gone. */
export const BROKEN_FIRMWARE: FirmwareVersion = [2, 5, 8];

export const formatVersion = (v: FirmwareVersion): string => v.join('.');
export const sameVersion = (a: FirmwareVersion, b: FirmwareVersion): boolean =>
  a[0] === b[0] && a[1] === b[1] && a[2] === b[2];
export const isKnownFirmware = (v: FirmwareVersion): boolean => KNOWN_FIRMWARE.some((k) => sameVersion(k, v));

export const BACKLIGHT_EFFECTS = [
  'Off', 'Custom', 'Static', 'Breathe', 'Cycle', 'Cycle left/right', 'Cycle up/down', 'Cycle out/in',
  'Rainbow moving', 'Pinwheel', 'Spiral', 'Rainbow beacon', 'Reactive simple', 'Reactive wide',
  'Reactive nexus', 'Splash',
] as const;

export const LIGHTBAR_EFFECTS = [
  'Off', 'Static', 'Breathe', 'Cycle', 'Cycle left', 'Cycle right', 'Gravity pendulum', 'Key depth',
] as const;

/** Quick sets of the official app: initial actuation / actuation / reset, in 0.01 mm. */
export const ACTUATION_PRESETS = [
  { name: 'Extreme', init: 10, press: 2, release: 4 },
  { name: 'Fast', init: 0, press: 20, release: 20 },
  { name: 'Normal', init: 0, press: 200, release: 200 },
] as const;
