export interface CaptureFrameOptions {
  maxWidth?: number;
  quality?: number;
}

export const DEFAULT_CAPTURE_MAX_WIDTH = 640;
export const DEFAULT_CAPTURE_QUALITY = 0.8;

const JPEG_DATA_URL_PREFIX = 'data:image/jpeg;base64,';

/**
 * Captures the tracker video element as a downscaled JPEG data URL.
 * Returns null when the video is not ready or encoding fails; callers show a clear message.
 */
export function captureFrameDataUrl(
  video: HTMLVideoElement | null,
  options: CaptureFrameOptions = {}
): string | null {
  if (!video || video.readyState < 2 || video.videoWidth <= 0 || video.videoHeight <= 0) {
    return null;
  }

  try {
    const maxWidth = options.maxWidth ?? DEFAULT_CAPTURE_MAX_WIDTH;
    const quality = options.quality ?? DEFAULT_CAPTURE_QUALITY;
    const scale = Math.min(1, maxWidth / video.videoWidth);
    const width = Math.max(1, Math.round(video.videoWidth * scale));
    const height = Math.max(1, Math.round(video.videoHeight * scale));

    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;

    const context = canvas.getContext('2d');
    if (!context) {
      return null;
    }

    context.drawImage(video, 0, 0, width, height);
    const dataUrl = canvas.toDataURL('image/jpeg', quality);
    if (!dataUrl.startsWith(JPEG_DATA_URL_PREFIX) || dataUrl.length <= JPEG_DATA_URL_PREFIX.length) {
      return null;
    }
    return dataUrl;
  } catch {
    return null;
  }
}
