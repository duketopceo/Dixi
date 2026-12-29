import { beforeEach, describe, expect, it, vi } from 'vitest';

const { analyzeVisionMock } = vi.hoisted(() => ({
  analyzeVisionMock: vi.fn(),
}));

vi.mock('../../services/api', () => ({
  apiService: {
    analyzeVision: analyzeVisionMock,
  },
}));

import { useAIStore } from '../aiStore';

const FRAME = 'data:image/jpeg;base64,encoded-frame';

describe('AI store askScene', () => {
  beforeEach(() => {
    analyzeVisionMock.mockReset();
    useAIStore.setState({
      latestResponse: null,
      responseHistory: [],
      chatHistory: [],
      isProcessing: false,
      isStreaming: false,
      streamingText: '',
      autoAnalysisEnabled: false,
    });
  });

  it('sets processing while the request runs and records a vision response on success', async () => {
    let resolveRequest: (value: unknown) => void = () => undefined;
    analyzeVisionMock.mockReturnValue(new Promise((resolve) => {
      resolveRequest = resolve;
    }));

    const request = useAIStore.getState().askScene('  What is on the wall?  ', FRAME);

    expect(useAIStore.getState().isProcessing).toBe(true);
    expect(analyzeVisionMock).toHaveBeenCalledWith('What is on the wall?', FRAME);

    resolveRequest({ text: 'A person waving.', metadata: { model: 'llava:7b' } });

    await expect(request).resolves.toBe(true);
    const state = useAIStore.getState();
    expect(state.isProcessing).toBe(false);
    expect(state.latestResponse).toEqual(expect.objectContaining({
      query: 'What is on the wall?',
      response: 'A person waving.',
      analysisType: 'vision',
      metadata: expect.objectContaining({ model: 'llava:7b', analysisType: 'vision' }),
    }));
    expect(state.responseHistory).toHaveLength(1);
    expect(state.chatHistory).toHaveLength(0);
  });

  it('classifies WebSocket vision responses from metadata without duplicating chat history', () => {
    useAIStore.getState().setLatestResponse({
      query: 'What is that?',
      response: 'A red cube.',
      metadata: { analysisType: 'vision', model: 'llava:7b' },
      timestamp: Date.now(),
    });

    const state = useAIStore.getState();
    expect(state.latestResponse).toEqual(expect.objectContaining({
      query: 'What is that?',
      response: 'A red cube.',
      analysisType: 'vision',
    }));
    expect(state.responseHistory[0]?.analysisType).toBe('vision');
    expect(state.chatHistory).toHaveLength(0);
    expect(state.isProcessing).toBe(false);
  });

  it('clears processing and records a friendly error response on failure', async () => {
    analyzeVisionMock.mockRejectedValue(new Error('Vision model not available\n    at handler (route.ts:1)'));

    const result = await useAIStore.getState().askScene('What is this?', FRAME);

    expect(result).toBe(false);
    const state = useAIStore.getState();
    expect(state.isProcessing).toBe(false);
    expect(state.latestResponse?.analysisType).toBe('error');
    expect(state.latestResponse?.response).toContain('Vision model not available');
    expect(state.latestResponse?.response).not.toContain('at handler');
    expect(state.responseHistory).toHaveLength(1);
  });

  it('uses the fallback message for non-errors and overlong messages', async () => {
    analyzeVisionMock.mockRejectedValueOnce('raw string failure');
    await useAIStore.getState().askScene('Question one?', FRAME);
    expect(useAIStore.getState().latestResponse?.response).toMatch(/Could not analyze the scene/i);

    analyzeVisionMock.mockRejectedValueOnce(new Error('x'.repeat(250)));
    await useAIStore.getState().askScene('Question two?', FRAME);
    expect(useAIStore.getState().latestResponse?.response).toMatch(/Could not analyze the scene/i);
    expect(useAIStore.getState().latestResponse?.response.length).toBeLessThan(200);
  });

  it('treats an empty model response as a failure', async () => {
    analyzeVisionMock.mockResolvedValue({ text: '', metadata: {} });

    const result = await useAIStore.getState().askScene('What is this?', FRAME);

    expect(result).toBe(false);
    expect(useAIStore.getState().latestResponse?.analysisType).toBe('error');
    expect(useAIStore.getState().latestResponse?.response).toMatch(/empty response/i);
  });

  it('sends nothing for an empty or whitespace prompt', async () => {
    const result = await useAIStore.getState().askScene('   ', FRAME);

    expect(result).toBe(false);
    expect(analyzeVisionMock).not.toHaveBeenCalled();
    expect(useAIStore.getState().isProcessing).toBe(false);
    expect(useAIStore.getState().latestResponse).toBeNull();
  });

  it('omits the image argument when no frame is supplied', async () => {
    analyzeVisionMock.mockResolvedValue({ text: 'Captured frame.', metadata: {} });

    await useAIStore.getState().askScene('Describe the scene');

    expect(analyzeVisionMock).toHaveBeenCalledWith('Describe the scene', undefined);
  });
});
