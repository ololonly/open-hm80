/** Physical layout of the HM80, in key units (1u = one alphanumeric key). */
export interface KeyGeometry {
  /** Index of the key in the per-key table (0..83). */
  index: number;
  label: string;
  x: number;
  y: number;
  width: number;
}

/** The function row (and the screen) sits slightly apart from the rest. */
const FN_ROW_GAP = 0.15;

type RowItem = readonly [index: number, label: string, width: number, gapBefore: number];

const seq = (first: number, labels: string, gapAt: (i: number) => number = () => 0): RowItem[] =>
  Array.from(labels, (label, i) => [first + i, label, 1, gapAt(i)] as const);

/** Main block is 15u wide; the nav column starts 0.3u to its right. Space has three sensors. */
const ROWS: RowItem[][] = [
  [
    [0, 'Esc', 1, 0],
    ...Array.from({ length: 12 }, (_, i): RowItem => [i + 1, `F${i + 1}`, 1, i % 4 === 0 ? 0.25 : 0]),
    [13, 'PrtSc', 1, 0.25],
  ],
  [[14, '`', 1, 0], ...seq(15, '1234567890'), [25, '-', 1, 0], [26, '=', 1, 0], [27, 'Backspace', 2, 0],
   [28, 'Ins', 1, 0.3], [29, 'PgUp', 1, 0]],
  [[30, 'Tab', 1.5, 0], ...seq(31, 'QWERTYUIOP[]'), [43, '\\', 1.5, 0], [44, 'Del', 1, 0.3], [45, 'PgDn', 1, 0]],
  [[46, 'Caps', 1.75, 0], ...seq(47, "ASDFGHJKL;'"), [58, 'Enter', 2.25, 0]],
  [[59, 'Shift', 2.25, 0], ...seq(60, 'ZXCVBNM,./'), [70, 'Shift', 2.75, 0], [71, '↑', 1, 0.3]],
  [[72, 'Ctrl', 1.25, 0], [73, 'Win', 1.25, 0], [74, 'Alt', 1.25, 0], [75, 'Space', 2.25, 0],
   [76, 'Space', 1.75, 0], [77, 'Space', 2.25, 0], [78, 'Alt', 1.25, 0], [79, 'Fn', 1.25, 0],
   [80, 'Ctrl', 1.25, 0], [81, '←', 1, 0.55], [82, '↓', 1, 0], [83, '→', 1, 0]],
];

export const KEYS: readonly KeyGeometry[] = ROWS.flatMap((row, r) => {
  let x = 0;
  return row.map(([index, label, width, gap]) => {
    x += gap;
    const key = { index, label, x, y: r === 0 ? 0 : r + FN_ROW_GAP, width };
    x += width;
    return key;
  });
});

export const KEY_LABELS: ReadonlyMap<number, string> = new Map(KEYS.map((k) => [k.index, k.label]));

/** Size of the key area, in key units. The screen occupies the top-right corner. */
export const BOARD_WIDTH = 17.3;
export const BOARD_HEIGHT = 6 + FN_ROW_GAP;
export const SCREEN_RECT = { x: 15.3, y: 0, width: 2, height: 1 } as const;

export type KeyTone = 'alpha' | 'modifier' | 'dark' | 'accent';

/** Stock "retro" colorway: cream alphas, warm gray modifiers and nav, dark Enter and space, red Esc. */
const MODIFIER_KEYS = new Set([5, 6, 7, 8, 13, 27, 28, 29, 30, 44, 45, 46, 59, 70, 71, 72, 73, 74, 78, 79, 80, 81, 82, 83]);
const DARK_KEYS = new Set([58, 75, 76, 77]);

export const keyTone = (index: number): KeyTone =>
  index === 0 ? 'accent' : DARK_KEYS.has(index) ? 'dark' : MODIFIER_KEYS.has(index) ? 'modifier' : 'alpha';

export const WASD_KEYS: readonly number[] = [32, 47, 48, 49];
