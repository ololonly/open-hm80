import { memo } from 'react';
import type { CalibrationView, ProfileView, RealtimeReport } from '../session/session';
import { calibrationCounts, heatGradient, HEAT_STOPS, keyFace, usualDepth, type BoardInput } from './board';
import { mm } from './format';
import type { Section } from './Header';
import { BOARD_HEIGHT, BOARD_WIDTH, KEYS, SCREEN_RECT, keyTone } from './layout';

/** Pixels per key unit in the SVG's own coordinate system. */
const U = 60;
const GAP = 5;
const PAD = 0.4 * U;

interface Props {
  section: Section;
  profile: ProfileView | null;
  layer: number;
  selected: ReadonlySet<number>;
  realtime: RealtimeReport | null;
  /** The SOCD pairs of the layer shown, or null if it has none. */
  socd: readonly ([number, number] | null)[] | null;
  calibration: readonly (CalibrationView | null)[];
  /** Show the running calibration (measured or not) instead of the stored status. */
  calibrating: boolean;
  screenLines: readonly [string, string];
  onSelect: (key: number, additive: boolean) => void;
  /** Told which key the pointer is over, null when it leaves; only where a section shows the hovered key. */
  onHover?: (key: number | null) => void;
}

/**
 * The keyboard drawn in its stock colorway. Every key shows its label, the selection and, for the key being pressed,
 * how far it has travelled (filled from the top); what else it shows depends on the section (see `keyFace`).
 */
export const KeyboardView = memo(function KeyboardView(props: Props) {
  const { section, profile, layer, selected, realtime, screenLines, onSelect, onHover } = props;
  const input: BoardInput = { ...props };
  const usual = profile ? usualDepth(profile, layer) : 0;
  const width = BOARD_WIDTH * U + PAD * 2;
  const height = BOARD_HEIGHT * U + PAD * 2;
  return (
    <svg className="board" viewBox={`0 0 ${width} ${height}`} role="group" aria-label="Keyboard layout">
      <rect className="board-case" x={1} y={1} width={width - 2} height={height - 2} rx={16} />
      <g transform={`translate(${PAD} ${PAD})`}>
        <g>
          <rect
            className={`board-screen${section === 'screen' ? ' outlined' : ''}`}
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
          const travel = profile ? profile.keys[0]![key.index]!.travel * 10 : 3300; // in micrometers
          const depth = live ? Math.max(0, Math.min(live.depthUm / travel, 1)) : 0;
          const face = keyFace(input, key, w - 18, usual);
          const classes = [
            'key',
            `key-${keyTone(key.index)}`,
            isSelected && 'selected',
            live?.triggered && 'triggered',
            face.heat && (face.heat.light ? 'heat light' : 'heat'),
            ...face.classes,
          ]
            .filter(Boolean)
            .join(' ');
          return (
            <g
              key={key.index}
              className={classes}
              role="checkbox"
              aria-checked={isSelected}
              aria-label={key.label + face.aria}
              tabIndex={0}
              // With Shift held Chromium shows the keyboard focus ring on a clicked key: clicks do not take focus.
              onMouseDown={(e) => e.preventDefault()}
              onClick={(e) => onSelect(key.index, e.shiftKey || e.ctrlKey || e.metaKey)}
              onMouseEnter={onHover && (() => onHover(key.index))}
              onMouseLeave={onHover && (() => onHover(null))}
              onKeyDown={(e) => {
                if (e.key === ' ' || e.key === 'Enter') {
                  e.preventDefault();
                  onSelect(key.index, true);
                }
              }}
            >
              <rect className="key-cap" x={x} y={y} width={w} height={h} rx={7} style={face.heat ? { fill: face.heat.fill } : undefined} />
              {depth > 0 && <rect className="key-depth" x={x} y={y} width={w} height={h * depth} rx={7} />}
              {face.classes.includes('cal-ok') && <rect className="key-bar" x={x + 1} y={y + h - 5} width={w - 2} height={4} rx={2} />}
              <text className={`key-label${face.small ? ' small' : ''}`} x={x + 8} y={y + 19}>
                {face.legend}
              </text>
              {face.tag && (
                <g className="key-tag">
                  <rect x={x + 6} y={y + h - 19} width={face.tag.length * 6 + 6} height={13} rx={3} />
                  <text x={x + 9} y={y + h - 9}>
                    {face.tag}
                  </text>
                </g>
              )}
              {face.badge && (
                <g className={`key-badge ${face.badge.tone}`}>
                  <circle cx={x + w - 11} cy={y + 12} r={7.5} />
                  <text x={x + w - 11} y={y + 16} textAnchor="middle">
                    {face.badge.text}
                  </text>
                </g>
              )}
              {face.mark && <circle className="key-mark" cx={x + w - 7} cy={y + 8} r={3} />}
              {face.value && (
                <text className="key-value" x={x + w - 8} y={y + h - 9} textAnchor="end">
                  {face.value}
                </text>
              )}
              <rect className="key-ring" x={x + 1.5} y={y + 1.5} width={w - 3} height={h - 3} rx={6} />
            </g>
          );
        })}
      </g>
    </svg>
  );
});

const Swatch = ({ className }: { className: string }) => <span className={`swatch ${className}`} aria-hidden="true" />;

/** What the marks on the board mean in a section, under the board. */
export function BoardLegend(props: Omit<Props, 'realtime' | 'screenLines' | 'onSelect' | 'onHover' | 'selected'>) {
  const { section, profile, layer, calibration, calibrating } = props;
  if (section === 'calibration') {
    if (!calibration.some(Boolean)) {
      return <p className="caption">The keyboard sends its calibration table when it connects.</p>;
    }
    const n = calibrationCounts(calibration, calibrating);
    return calibrating ? (
      <p className="caption legend">
        <span><Swatch className="cal-measured" />Done · {n.measured}</span>
        <span><b className="legend-badge error">!</b>Failed · {n.failed}</span>
        <span><Swatch className="cal-waiting" />Untouched, keeps its calibration</span>
      </p>
    ) : (
      <p className="caption legend">
        <span><Swatch className="cal-ok" />Calibrated · {n.ok}</span>
        <span><b className="legend-badge error">!</b>Calibration error · {n.failed}</span>
        <span><Swatch className="cal-never" />Never calibrated · {n.never}</span>
        {n.unknown > 0 && <span>Unknown status · {n.unknown}</span>}
      </p>
    );
  }
  if (section === 'screen' || section === 'lighting') return null;
  if (!profile) return <p className="caption">Import a profile to see and edit per-key settings.</p>;
  if (section === 'actuation') {
    const [lo, hi] = [HEAT_STOPS[0]![0], HEAT_STOPS[HEAT_STOPS.length - 1]![0]];
    return (
      <p className="caption legend">
        <span>
          {lo} mm <span className="heat-scale" style={{ background: heatGradient() }} aria-hidden="true" /> {hi} mm
        </span>
        <span>Keys at {mm(usualDepth(profile, layer))} mm keep their colour.</span>
        <span><span className="legend-dot" aria-hidden="true" />sends something else</span>
      </p>
    );
  }
  if (section === 'keys') {
    return (
      <p className="caption legend">
        <span><span className="legend-dot" aria-hidden="true" />sends something else</span>
        {[['P/R', 'press / release'], ['S/L', 'short / long'], ['N×n', 'n taps per press'], ['RF', 'rapid fire'], ['L/H', 'light / heavy']].map(
          ([tag, text]) => (
            <span key={tag}><b className="legend-tag">{tag}</b>{text}</span>
          ),
        )}
      </p>
    );
  }
  return (
    <p className="caption legend">
      <span><b className="legend-badge pair1">1</b>Pair 1</span>
      <span><b className="legend-badge pair2">2</b>Pair 2</span>
    </p>
  );
}
