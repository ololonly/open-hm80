import { memo } from 'react';
import type { RealtimeReport } from '../protocol/host';
import { BOARD_HEIGHT, BOARD_WIDTH, KEYS, SCREEN_RECT, keyTone } from '../protocol/layout';
import type { Profile } from '../protocol/profile';
import { mm } from './format';

/** Pixels per key unit in the SVG's own coordinate system. */
const U = 60;
const GAP = 5;
const PAD = 0.4 * U;

interface Props {
  profile: Profile | null;
  layer: number;
  selected: ReadonlySet<number>;
  realtime: RealtimeReport | null;
  screenLines: readonly [string, string];
  onSelect: (key: number, additive: boolean) => void;
}

/**
 * The keyboard drawn in its stock colorway. Each key shows where it actuates on the layer shown; the key
 * being pressed fills from the top as far as it has travelled.
 */
export const KeyboardView = memo(function KeyboardView(props: Props) {
  const { profile, layer, selected, realtime, screenLines, onSelect } = props;
  const width = BOARD_WIDTH * U + PAD * 2;
  const height = BOARD_HEIGHT * U + PAD * 2;
  return (
    <svg className="board" viewBox={`0 0 ${width} ${height}`} role="group" aria-label="Keyboard layout">
      <rect className="board-case" x={1} y={1} width={width - 2} height={height - 2} rx={16} />
      <g transform={`translate(${PAD} ${PAD})`}>
        <g>
          <rect
            className="board-screen"
            x={SCREEN_RECT.x * U + GAP / 2}
            y={SCREEN_RECT.y * U + GAP / 2}
            width={SCREEN_RECT.width * U - GAP}
            height={SCREEN_RECT.height * U - GAP}
            rx={5}
          />
          <text className="board-screen-text" x={(SCREEN_RECT.x + 1) * U} y={0.42 * U} textAnchor="middle">
            {screenLines[0]}
          </text>
          <text className="board-screen-text dim" x={(SCREEN_RECT.x + 1) * U} y={0.72 * U} textAnchor="middle">
            {screenLines[1]}
          </text>
        </g>
        {KEYS.map((key) => {
          const x = key.x * U + GAP / 2;
          const y = key.y * U + GAP / 2;
          const w = key.width * U - GAP;
          const h = U - GAP;
          const isSelected = selected.has(key.index);
          const live = realtime?.key === key.index ? realtime : null;
          const travel = profile ? profile.get(0, key.index, 'travel') * 10 : 3300; // in micrometers
          const depth = live ? Math.max(0, Math.min(live.depthUm / travel, 1)) : 0;
          const value = profile ? mm(profile.get(layer, key.index, 'init') + profile.get(layer, key.index, 'press')) : '';
          const classes = ['key', `key-${keyTone(key.index)}`, isSelected && 'selected', live?.triggered && 'triggered']
            .filter(Boolean)
            .join(' ');
          return (
            <g
              key={key.index}
              className={classes}
              role="checkbox"
              aria-checked={isSelected}
              aria-label={`${key.label}${value ? `, actuates at ${value} millimetres` : ''}`}
              tabIndex={0}
              onClick={(e) => onSelect(key.index, e.shiftKey || e.ctrlKey || e.metaKey)}
              onKeyDown={(e) => {
                if (e.key === ' ' || e.key === 'Enter') {
                  e.preventDefault();
                  onSelect(key.index, true);
                }
              }}
            >
              <rect className="key-cap" x={x} y={y} width={w} height={h} rx={7} />
              {depth > 0 && <rect className="key-depth" x={x} y={y} width={w} height={h * depth} rx={7} />}
              <text className="key-label" x={x + 8} y={y + 19}>
                {key.label}
              </text>
              <text className="key-value" x={x + w - 8} y={y + h - 9} textAnchor="end">
                {value}
              </text>
              <rect className="key-ring" x={x + 1.5} y={y + 1.5} width={w - 3} height={h - 3} rx={6} />
            </g>
          );
        })}
      </g>
    </svg>
  );
});
