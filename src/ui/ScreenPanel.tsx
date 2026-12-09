import { useEffect, useRef, useState } from 'react';
import type { ScreenImage, ScreenState, SessionState } from '../session/session';
import { session } from '../session/useSession';
import { SCREEN_HEIGHT, SCREEN_MAX_FRAMES, SCREEN_WIDTH } from './constants';
import { fitScreen, formatDuration, screenSizes, uploadEstimate, uploadTiming } from './format';
import { InspectorFooter, Unavailable } from './Inspector';
import { uploadPercent, uploadRunning, type EditBlock } from './status';

/** An image read and scaled for the screen, and the name of its file. */
export type ChosenImage = ScreenImage & { name: string };

/** Where the upload stands: a short name, and what it means in a sentence. */
const STATE_TEXT: Record<ScreenState, [string, string]> = {
  waiting: ['Erasing', 'The keyboard is erasing its stored image. It asks for the new one when it is done.'],
  sending: ['Uploading', 'The keyboard is taking the image.'],
  done: ['Done', 'Uploaded. The keyboard has the whole image.'],
  cancelled: ['Cancelled', 'Upload cancelled.'],
  failed: ['Failed', 'The upload failed.'],
  interrupted: ['Interrupted', 'The upload was interrupted: the keyboard disconnected or stopped syncing.'],
};

/** After this many seconds without a request from the keyboard, the panel says so. */
const IDLE_NOTICE_SECS = 10;

/** A canvas of the given size to scale frames on. */
function scaler(width: number, height: number): CanvasRenderingContext2D {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context) throw new Error('Could not draw the image.');
  context.imageSmoothingQuality = 'high';
  return context;
}

/**
 * Decode every frame of a GIF with WebCodecs' `ImageDecoder`, scale each to fit the screen and collect their RGBA
 * into one buffer. In Chromium (WebView2) each decoded frame is the whole canvas with earlier frames already
 * composited. Like the reference (`gui.py:106-112`): one delay for all frames, the first that is not zero (else 0),
 * and a GIF with more than 120 frames is refused, not cut.
 */
async function readGif(file: File): Promise<ScreenImage> {
  if (typeof ImageDecoder === 'undefined') {
    throw new Error('This window cannot decode GIFs (it lacks the ImageDecoder API). Choose a PNG, JPG or BMP file.');
  }
  const decoder = new ImageDecoder({ data: await file.arrayBuffer(), type: 'image/gif' });
  try {
    await decoder.tracks.ready;
    await decoder.completed;
    const frames = decoder.tracks.selectedTrack?.frameCount ?? 0;
    if (frames < 1) throw new Error(`${file.name} has no frames.`);
    if (frames > SCREEN_MAX_FRAMES) {
      throw new Error(`${file.name} has ${frames} frames; the keyboard takes at most ${SCREEN_MAX_FRAMES}. Shorten it first.`);
    }
    let width = 0;
    let height = 0;
    let delayMs = 0;
    let context: CanvasRenderingContext2D | null = null;
    let rgba = new Uint8Array(0);
    for (let i = 0; i < frames; i++) {
      const { image } = await decoder.decode({ frameIndex: i });
      try {
        if (!context) {
          [width, height] = fitScreen(image.displayWidth, image.displayHeight, SCREEN_WIDTH, SCREEN_HEIGHT);
          context = scaler(width, height);
          rgba = new Uint8Array(width * height * 4 * frames);
        }
        // VideoFrame.duration is in microseconds; the file's delay field is a u16 of milliseconds.
        delayMs ||= Math.min(0xffff, Math.round((image.duration ?? 0) / 1000));
        context.clearRect(0, 0, width, height);
        context.drawImage(image, 0, 0, width, height);
      } finally {
        image.close();
      }
      rgba.set(context.getImageData(0, 0, width, height).data, i * width * height * 4);
    }
    return { width, height, frames, delayMs, rgba, alpha: false, ext: 'gif' };
  } catch (e) {
    throw e instanceof Error && e.message.includes(file.name) ? e : new Error(`Could not read ${file.name} as a GIF.`);
  } finally {
    decoder.close();
  }
}

/** Decode an image file, scale it to fit the screen (never up) and read its pixels. */
async function readImage(file: File): Promise<ScreenImage> {
  const ext = file.name.includes('.') ? (file.name.split('.').pop() ?? '').toLowerCase() : '';
  if (ext === 'gif') return readGif(file);
  if (!['png', 'jpg', 'jpeg', 'bmp'].includes(ext)) throw new Error('Choose a GIF, PNG, JPG or BMP file.');
  const bitmap = await createImageBitmap(file).catch(() => {
    throw new Error(`Could not read ${file.name} as an image.`);
  });
  const [width, height] = fitScreen(bitmap.width, bitmap.height, SCREEN_WIDTH, SCREEN_HEIGHT);
  const context = scaler(width, height);
  context.drawImage(bitmap, 0, 0, width, height);
  bitmap.close();
  const rgba = new Uint8Array(context.getImageData(0, 0, width, height).data.buffer);
  return { width, height, frames: 1, delayMs: 0, rgba, alpha: ext === 'png', ext };
}

interface Props {
  state: SessionState;
  /** The image chosen; App keeps it so it survives a switch to another section. */
  image: ChosenImage | null;
  onImage: (image: ChosenImage | null) => void;
  block: EditBlock | null;
}

/**
 * Put a still image or an animated GIF on the keyboard's screen. The window only decodes and scales it; the core builds the file the
 * keyboard stores and runs the upload.
 */
export function ScreenPanel({ state, image, onImage, block }: Props) {
  const fileInput = useRef<HTMLInputElement>(null);
  const preview = useRef<HTMLCanvasElement>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [startedAt, setStartedAt] = useState<number | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const upload = state.screenUpload;
  const running = uploadRunning(state);

  // The preview plays the frames from the buffer that is sent, at the GIF's one delay.
  useEffect(() => {
    const canvas = preview.current;
    const context = canvas?.getContext('2d');
    if (!canvas || !context || !image) return;
    canvas.width = image.width;
    canvas.height = image.height;
    const size = image.width * image.height * 4;
    const draw = (i: number) =>
      context.putImageData(
        new ImageData(new Uint8ClampedArray(image.rgba.buffer, image.rgba.byteOffset + i * size, size), image.width),
        0,
        0,
      );
    draw(0);
    if (image.frames < 2) return;
    let frame = 0;
    const timer = setInterval(() => draw((frame = (frame + 1) % image.frames)), Math.max(image.delayMs, 20));
    return () => clearInterval(timer);
  }, [image]);

  // Elapsed time while an upload runs; it stops counting when the upload ends.
  useEffect(() => {
    if (!running) return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [running]);

  const choose = async (file: File) => {
    try {
      onImage({ ...(await readImage(file)), name: file.name });
      setProblem(null);
    } catch (e) {
      onImage(null);
      setProblem(e instanceof Error ? e.message : String(e));
    }
  };
  const report = (sent: Promise<void>) =>
    void sent.then(
      () => setProblem(null),
      (e: unknown) => setProblem(e instanceof Error ? e.message : String(e)),
    );
  const sizes = image && screenSizes(image.width, image.height, image.frames, image.ext.replace('jpeg', 'jpg'));
  const estimate = sizes && uploadEstimate(sizes);
  const percent = upload ? uploadPercent(upload) : 0;
  const ended = upload && !running ? upload.state : null;

  // While it runs, the progress comes first; afterwards it stays under the image with how the upload ended.
  const progress = upload && (
    <div className="group">
      <div className="row between">
        <span className="fact">{STATE_TEXT[upload.state][0]}</span>
        <span>{percent}%</span>
      </div>
      <progress max={Math.max(upload.total, 1)} value={upload.sent} aria-label="Upload progress" />
      <p className="note">
        {upload.sent} of {upload.total} bytes.{' '}
        {uploadTiming(startedAt === null ? null : (now - startedAt) / 1000, running ? upload.idleSecs : null)}
      </p>
      <p className={`note${ended === 'done' ? ' ok' : ended && ended !== 'cancelled' ? ' warn' : ''}`}>
        {STATE_TEXT[upload.state][1]}
      </p>
      {upload.error && <p className="note warn">{upload.error}</p>}
      {running && upload.idleSecs !== null && upload.idleSecs >= IDLE_NOTICE_SECS && (
        <p className="note warn">
          The keyboard has not asked for data for {upload.idleSecs} s.
          {upload.state === 'waiting' ? ' Erasing can take a while; ' : ' '}
          You can wait or cancel.
        </p>
      )}
      {running && (
        <p className="note">Other settings are locked until the upload ends. Closing the window or quitting the app cancels it.</p>
      )}
    </div>
  );

  return (
    <section className="panel">
      {running && progress}
      <Unavailable block={block}>
        <div className="slot file">
          <svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
            <rect x="3" y="4" width="14" height="12" rx="2" />
            <path d="M3 13l4-4 4 4 2-2 4 4" />
          </svg>
          <div className="file-name">
            <p className="fact">{image ? image.name : 'No image chosen'}</p>
            <p className="note">
              {image && sizes
                ? `${image.frames > 1 ? `${image.frames} frames` : 'Still image'} · ${Math.ceil(sizes.file / 1024)} KB on the keyboard`
                : 'GIF, PNG, JPG or BMP. Animations up to 120 frames.'}
            </p>
          </div>
          <button disabled={running} onClick={() => fileInput.current?.click()}>
            {image ? 'Change…' : 'Choose…'}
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
        {image ? (
          <>
            <div className="screen-preview" role="img" aria-label={`Preview of ${image.name} on the ${SCREEN_WIDTH} × ${SCREEN_HEIGHT} screen`}>
              <canvas
                ref={preview}
                style={{ width: `${(image.width * 100) / SCREEN_WIDTH}%`, height: `${(image.height * 100) / SCREEN_HEIGHT}%` }}
              />
            </div>
            <p className="note">
              Sent at {image.width} × {image.height}
              {image.alpha ? ', with transparency' : ''}
              {image.ext === 'gif' && `, ${image.frames} frame${image.frames === 1 ? '' : 's'}, ${image.delayMs} ms each`}.
              {estimate &&
                ` About ${formatDuration(estimate.erase)} for the keyboard to prepare its storage, then about ${formatDuration(estimate.transfer)} to upload (the reference driver's estimate, not a measurement).`}
            </p>
            {!running && (
              <p className="note warn">
                Before it takes the new image, the keyboard erases the one it stores. Keep the keyboard plugged in and
                this window open until the upload ends: closing the window or quitting the app cancels the upload.
              </p>
            )}
          </>
        ) : (
          <p className="note">
            The image is fitted into the {SCREEN_WIDTH} × {SCREEN_HEIGHT} screen and keeps its aspect ratio; a smaller
            one is not enlarged. Transparency is kept for PNG files. A GIF can have up to {SCREEN_MAX_FRAMES} frames, and
            the first frame's delay is used for all of them.
          </p>
        )}
      </Unavailable>
      {!running && progress}

      <InspectorFooter
        result={
          problem
            ? { text: problem, tone: 'warn' }
            : running
              ? { text: 'Keep the keyboard plugged in until the upload ends.' }
              : !block && !state.liveSettings
                ? { text: 'Uploading starts once the keyboard has reported its settings.' }
                : null
        }
      >
        <button
          className="primary"
          disabled={!image || !!block || running || !state.liveSettings || state.calibrating}
          onClick={() =>
            image &&
            report(
              session.startScreenUpload(image).then(() => {
                setStartedAt(Date.now());
                setNow(Date.now());
              }),
            )
          }
        >
          Upload
        </button>
        {running && <button onClick={() => report(session.cancelScreenUpload())}>Cancel upload</button>}
      </InspectorFooter>
    </section>
  );
}
