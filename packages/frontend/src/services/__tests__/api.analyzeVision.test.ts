import { beforeEach, describe, expect, it, vi } from 'vitest';

const { postMock } = vi.hoisted(() => ({ postMock: vi.fn() }));

vi.mock('axios', () => {
  const isAxiosError = vi.fn(() => false);
  const create = vi.fn(() => ({
    post: postMock,
    interceptors: {
      request: { use: vi.fn() },
      response: { use: vi.fn() },
    },
  }));
  return {
    default: { create, isAxiosError },
    isAxiosError,
  };
});

import { apiService } from '../api';

describe('apiService.analyzeVision', () => {
  beforeEach(() => {
    postMock.mockReset();
    postMock.mockResolvedValue({ data: { text: 'A red square.', metadata: {} } });
  });

  it('posts only the prompt when no image is supplied and keeps the 60 second timeout', async () => {
    const result = await apiService.analyzeVision('What is this?');

    expect(result).toEqual({ text: 'A red square.', metadata: {} });
    expect(postMock).toHaveBeenCalledWith(
      '/ai/vision/analyze',
      { prompt: 'What is this?' },
      { timeout: 60000 }
    );
  });

  it('includes the image when a frame is supplied', async () => {
    const image = 'data:image/jpeg;base64,encoded-frame';

    await apiService.analyzeVision('What is on the wall?', image);

    expect(postMock).toHaveBeenCalledWith(
      '/ai/vision/analyze',
      { prompt: 'What is on the wall?', image },
      { timeout: 60000 }
    );
  });

  it('does not add an image field for an empty string', async () => {
    await apiService.analyzeVision('Describe the scene', '');

    expect(postMock).toHaveBeenCalledWith(
      '/ai/vision/analyze',
      { prompt: 'Describe the scene' },
      { timeout: 60000 }
    );
  });
});
