import { afterEach, describe, expect, it, vi } from 'vitest';
import { captureFrameDataUrl } from '../captureFrame';

function makeVideo(width: number, height: number, readyState = 4): HTMLVideoElement {
  return { videoWidth: width, videoHeight: height, readyState } as unknown as HTMLVideoElement;
}

function mockCanvas() {
  const drawImage = vi.fn();
  const getContextSpy = vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    drawImage,
  } as unknown as CanvasRenderingContext2D);
  let lastSize = { width: 0, height: 0 };
  const toDataURLSpy = vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockImplementation(
    function (this: HTMLCanvasElement) {
      lastSize = { width: this.width, height: this.height };
      return 'data:image/jpeg;base64,encoded-frame';
    }
  );
  return { drawImage, getContextSpy, toDataURLSpy, getLastSize: () => lastSize };
}

describe('captureFrameDataUrl', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('returns null when the video is missing', () => {
    const { getContextSpy, toDataURLSpy } = mockCanvas();

    expect(captureFrameDataUrl(null)).toBeNull();
    expect(getContextSpy).not.toHaveBeenCalled();
    expect(toDataURLSpy).not.toHaveBeenCalled();
  });

  it('returns null when the video is not ready or has no dimensions', () => {
    const { getContextSpy, toDataURLSpy } = mockCanvas();

    expect(captureFrameDataUrl(makeVideo(1280, 720, 1))).toBeNull();
    expect(captureFrameDataUrl(makeVideo(0, 720))).toBeNull();
    expect(captureFrameDataUrl(makeVideo(1280, 0))).toBeNull();
    expect(getContextSpy).not.toHaveBeenCalled();
    expect(toDataURLSpy).not.toHaveBeenCalled();
  });

  it('downscales a landscape frame to 640 px wide and encodes JPEG at 0.8', () => {
    const { drawImage, toDataURLSpy, getLastSize } = mockCanvas();
    const video = makeVideo(1280, 720);

    const result = captureFrameDataUrl(video);

    expect(result).toBe('data:image/jpeg;base64,encoded-frame');
    expect(getLastSize()).toEqual({ width: 640, height: 360 });
    expect(drawImage).toHaveBeenCalledWith(video, 0, 0, 640, 360);
    expect(toDataURLSpy).toHaveBeenCalledWith('image/jpeg', 0.8);
  });

  it('downscales portrait frames proportionally and does not upscale narrow frames', () => {
    const { drawImage, getLastSize } = mockCanvas();
    const portrait = makeVideo(720, 1280);
    expect(captureFrameDataUrl(portrait)).not.toBeNull();
    expect(getLastSize()).toEqual({ width: 640, height: 1138 });

    const narrow = makeVideo(480, 270);
    expect(captureFrameDataUrl(narrow)).not.toBeNull();
    expect(getLastSize()).toEqual({ width: 480, height: 270 });
    expect(drawImage).toHaveBeenLastCalledWith(narrow, 0, 0, 480, 270);
  });

  it('returns null when no 2D context is available', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    expect(captureFrameDataUrl(makeVideo(640, 480))).toBeNull();
  });

  it('returns null when drawing or encoding throws', () => {
    const { drawImage } = mockCanvas();
    drawImage.mockImplementationOnce(() => {
      throw new Error('draw failed');
    });
    expect(captureFrameDataUrl(makeVideo(640, 480))).toBeNull();

    const { toDataURLSpy } = mockCanvas();
    toDataURLSpy.mockImplementationOnce(() => {
      throw new Error('tainted canvas');
    });
    expect(captureFrameDataUrl(makeVideo(640, 480))).toBeNull();
  });

  it('returns null when encoding yields a non-JPEG or empty data URL', () => {
    const { toDataURLSpy } = mockCanvas();
    toDataURLSpy.mockReturnValueOnce('data:image/png;base64,abc');
    expect(captureFrameDataUrl(makeVideo(640, 480))).toBeNull();

    toDataURLSpy.mockReturnValueOnce('data:image/jpeg;base64,');
    expect(captureFrameDataUrl(makeVideo(640, 480))).toBeNull();
  });
});
