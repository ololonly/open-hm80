import { useEffect, useRef, useState } from 'react';
import type { ScreenImage, ScreenState, SessionState } from '../session/session';
import { session } from '../session/useSession';
import { SCREEN_HEIGHT, SCREEN_WIDTH } from './constants';
import { fitScreen } from './format';

const STATE_TEXT: Record<ScreenState, string> = {
  waiting: 'The keyboard is erasing its stored image. It asks for the new one when it is done.',
  sending: 'Uploading.',
  done: 'Uploaded. The keyboard has the whole image.',
  cancelled: 'Upload cancelled.',
  failed: 'The upload failed.',
  interrupted: 'The upload was interrupted: the keyboard disconnected or stopped syncing.',
};

/** After this many seconds without a request from the keyboard, the panel says so. */
const IDLE_NOTICE_SECS = 10;

/** Decode an image file, scale it to fit the screen (never up) and read its pixels. */
async function readImage(file: File): Promise<ScreenImage> {
  const ext = file.name.includes('.') ? (file.name.split('.').pop() ?? '').toLowerCase() : '';
  if (ext === 'gif') throw new Error('Animated GIFs are not supported yet. Choose a PNG, JPG or BMP file.');
  if (!['png', 'jpg', 'jpeg', 'bmp'].includes(ext)) throw new Error('Choose a PNG, JPG or BMP file.');
  const bitmap = await createImageBitmap(file).catch(() => {
    throw new Error(`Could not read ${file.name} as an image.`);
  });
  const [width, height] = fitScreen(bitmap.width, bitmap.height, SCREEN_WIDTH, SCREEN_HEIGHT);
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Could not draw the image.');
  context.imageSmoothingQuality = 'high';
  context.drawImage(bitmap, 0, 0, width, height);
  bitmap.close();
  return { width, height, rgba: context.getImageData(0, 0, width, height).data, alpha: ext === 'png', ext };
}

/**
 * Put a still image on the keyboard's screen. The window only decodes and scales it; the core builds the file the
 * keyboard stores and runs the upload.
 */
export function ScreenPanel({ state }: { state: SessionState }) {
  const fileInput = useRef<HTMLInputElement>(null);
  const preview = useRef<HTMLCanvasElement>(null);
  const [image, setImage] = useState<(ScreenImage & { name: string }) | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const upload = state.screenUpload;
  const running = upload?.state === 'waiting' || upload?.state === 'sending';

  useEffect(() => {
    const canvas = preview.current;
    if (!canvas || !image) return;
    canvas.width = image.width;
    canvas.height = image.height;
    canvas.getContext('2d')?.putImageData(new ImageData(Uint8ClampedArray.from(image.rgba), image.width), 0, 0);
  }, [image]);

  const choose = async (file: File) => {
    try {
      setImage({ ...(await readImage(file)), name: file.name });
      setProblem(null);
    } catch (e) {
      setImage(null);
      setProblem(e instanceof Error ? e.message : String(e));
    }
  };
  const report = (sent: Promise<void>) =>
    void sent.then(
      () => setProblem(null),
      (e: unknown) => setProblem(e instanceof Error ? e.message : String(e)),
    );
  const percent = upload && upload.total > 0 ? Math.floor((upload.sent * 100) / upload.total) : 0;

  return (
    <section className="panel">
      <h2>
        Screen
        {running && <span className="tag live">Uploading</span>}
      </h2>
      <p>
        Put a still image on the keyboard's {SCREEN_WIDTH}×{SCREEN_HEIGHT} screen. A larger image is scaled down to
        fit. PNG, JPG and BMP files work; transparency is kept for PNG files.
      </p>
      <div className="row">
        <button disabled={running} onClick={() => fileInput.current?.click()}>
          Choose image…
        </button>
      </div>
      <input
        ref={fileInput}
        type="file"
        accept=".png,.jpg,.jpeg,.bmp,.gif"
        hidden
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = '';
          if (file) void choose(file);
        }}
      />
      {image && (
        <>
          <div className="screen-preview" aria-label="Preview at the screen's size">
            <canvas
              ref={preview}
              style={{ width: `${(image.width * 100) / SCREEN_WIDTH}%`, height: `${(image.height * 100) / SCREEN_HEIGHT}%` }}
            />
          </div>
          <p className="note">
            {image.name}: sent at {image.width}×{image.height}
            {image.alpha ? ', with transparency' : ''}.
          </p>
          <p className="note warn">
            Before it takes the new image, the keyboard erases the image it stores. Keep the keyboard plugged in and
            the app open until the upload ends. Closing this window or quitting the app cancels the upload.
          </p>
        </>
      )}
      <div className="row">
        {running ? (
          <button onClick={() => report(session.cancelScreenUpload())}>Cancel</button>
        ) : (
          <button
            className="primary"
            disabled={!image || !state.liveSettings || state.calibrating}
            onClick={() => image && report(session.startScreenUpload(image))}
          >
            Upload
          </button>
        )}
      </div>
      {!state.liveSettings && !running && (
        <p className="note">Uploading needs the keyboard syncing and its settings reported.</p>
      )}
      {state.calibrating && <p className="note">Stop calibration first.</p>}
      {upload && (
        <>
          <progress max={Math.max(upload.total, 1)} value={upload.sent} />
          <p className="note">
            {percent}% ({upload.sent} of {upload.total} bytes). {STATE_TEXT[upload.state]}
          </p>
          {upload.error && <p className="note warn">{upload.error}</p>}
          {running && upload.idleSecs !== null && upload.idleSecs >= IDLE_NOTICE_SECS && (
            <p className="note warn">
              The keyboard has not asked for data for {upload.idleSecs} s.
              {upload.state === 'waiting' ? ' Erasing can take a while; ' : ' '}
              You can wait or cancel.
            </p>
          )}
          {running && <p className="note">Other settings are locked until the upload ends.</p>}
        </>
      )}
      {problem && <p className="note warn">{problem}</p>}
    </section>
  );
}
