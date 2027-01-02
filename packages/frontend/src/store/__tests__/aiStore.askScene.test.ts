import { beforeEach, describe, expect, it, vi } from 'vitest';

const { analyzeVisionMock, sendAIQueryMock, analyzeTrackingMock } = vi.hoisted(() => ({
  analyzeVisionMock: vi.fn(),
  sendAIQueryMock: vi.fn(),
  analyzeTrackingMock: vi.fn(),
}));

vi.mock('../../services/api', () => ({
  apiService: {
    analyzeVision: analyzeVisionMock,
    sendAIQuery: sendAIQueryMock,
    analyzeTracking: analyzeTrackingMock,
  },
}));

import { useAIStore } from '../aiStore';
import { useAppStore } from '../../app/appStore';

const FRAME = 'data:image/jpeg;base64,encoded-frame';

describe('AI store askScene', () => {
  beforeEach(() => {
    analyzeVisionMock.mockReset();
    useAppStore.setState({ askOpen: false });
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
    expect(analyzeVisionMock).toHaveBeenCalledWith('What is on the wall?', FRAME, expect.any(String));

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

    expect(analyzeVisionMock).toHaveBeenCalledWith('Describe the scene', undefined, expect.any(String));
  });

  function deferred(mock: typeof analyzeVisionMock) {
    let resolve: (value: unknown) => void = () => undefined;
    let reject: (reason: unknown) => void = () => undefined;
    mock.mockReturnValueOnce(new Promise((res, rej) => {
      resolve = res;
      reject = rej;
    }));
    return { resolve, reject };
  }

  it.each(['success', 'failure'])(
    'ignores the late %s of a superseded scene question',
    async (outcome) => {
      const older = deferred(analyzeVisionMock);
      const newer = deferred(analyzeVisionMock);
      const first = useAIStore.getState().askScene('Older?', FRAME);
      const second = useAIStore.getState().askScene('Newer?', FRAME);

      newer.resolve({ text: 'New answer.' });
      await expect(second).resolves.toBe(true);
      if (outcome === 'success') older.resolve({ text: 'Old answer.' });
      else older.reject(new Error('old failure'));

      await expect(first).resolves.toBeNull();
      expect(useAIStore.getState().latestResponse?.response).toBe('New answer.');
      expect(useAIStore.getState().responseHistory).toHaveLength(1);
    }
  );

  it('drops its own late broadcast after another client asked the same thing', async () => {
    analyzeVisionMock.mockResolvedValueOnce({ text: 'Old answer.' });
    await useAIStore.getState().askScene('Same?', FRAME);
    const ownId = analyzeVisionMock.mock.calls[0][2];
    useAIStore.getState().setLatestResponse({
      query: 'Same?', response: 'Theirs.', requestId: 'other-client', timestamp: 1,
    });
    analyzeVisionMock.mockResolvedValueOnce({ text: 'New answer.' });
    await useAIStore.getState().askScene('Newer?', FRAME);

    useAIStore.getState().setLatestResponse({
      query: 'Same?', response: 'Old answer.', requestId: ownId, timestamp: 2,
    });

    expect(useAIStore.getState().latestResponse?.response).toBe('New answer.');
  });

  const background = {
    'auto-analysis': async () => {
      analyzeTrackingMock.mockResolvedValueOnce({ analysis: { text: 'Background.' } });
      await useAIStore.getState().analyzeTracking(undefined, { background: true });
    },
    'a gesture query': async () => {
      sendAIQueryMock.mockResolvedValueOnce({ text: 'Background.' });
      await useAIStore.getState().sendQuery('Pointing?', undefined, { background: true });
    },
    'a foreign broadcast': async () => {
      useAIStore.getState().setLatestResponse({ query: 'wave', response: 'Background.', timestamp: 1 });
    },
  };

  describe.each(Object.entries(background))('%s', (_name, run) => {
    it('neither answers over a pending question nor ends its processing', async () => {
      const question = deferred(analyzeVisionMock);
      const pending = useAIStore.getState().askScene('Mine?', FRAME);

      await run();

      expect(useAIStore.getState().isProcessing).toBe(true);
      expect(useAIStore.getState().latestResponse).toBeNull();
      question.resolve({ text: 'My answer.' });
      await expect(pending).resolves.toBe(true);
    });

    it('leaves the answer on screen alone, and resumes once the ask bar closes', async () => {
      useAppStore.setState({ askOpen: true });
      analyzeVisionMock.mockResolvedValueOnce({ text: 'My answer.' });
      await useAIStore.getState().askScene('Mine?', FRAME);

      await run();
      expect(useAIStore.getState().latestResponse?.response).toBe('My answer.');

      useAppStore.setState({ askOpen: false });
      await run();
      expect(useAIStore.getState().latestResponse?.response).toBe('Background.');
    });
  });

  it('does not let analysis started before a question replace its answer', async () => {
    const analysis = deferred(analyzeTrackingMock);
    const early = useAIStore.getState().analyzeTracking(undefined, { background: true });
    analyzeVisionMock.mockResolvedValueOnce({ text: 'My answer.' });
    await useAIStore.getState().askScene('Mine?', FRAME);

    analysis.resolve({ analysis: { text: 'Background.' } });

    await expect(early).resolves.toBe(false);
    expect(useAIStore.getState().latestResponse?.response).toBe('My answer.');
  });

  it('drops the WebSocket echo of its own questions, in any order', async () => {
    analyzeVisionMock.mockResolvedValueOnce({ text: 'Old answer.' });
    await useAIStore.getState().askScene('Older?', FRAME);
    const newer = deferred(analyzeVisionMock);
    const second = useAIStore.getState().askScene('Newer?', FRAME);

    useAIStore.getState().setLatestResponse({
      query: 'Older?',
      response: 'Old answer.',
      requestId: analyzeVisionMock.mock.calls[0][2],
      timestamp: 1,
    });
    expect(useAIStore.getState().isProcessing).toBe(true);
    newer.resolve({ text: 'New answer.' });
    await second;

    expect(useAIStore.getState().latestResponse?.response).toBe('New answer.');
    expect(useAIStore.getState().responseHistory).toHaveLength(2);
  });

  it('keeps a late text answer in chat history without replacing a newer scene answer', async () => {
    const older = deferred(sendAIQueryMock);
    const first = useAIStore.getState().sendQueryWithTracking('Older text?');
    analyzeVisionMock.mockResolvedValueOnce({ text: 'New answer.' });
    await useAIStore.getState().askScene('Newer?', FRAME);

    older.resolve({ text: 'Old answer.' });
    await first;

    expect(useAIStore.getState().latestResponse?.response).toBe('New answer.');
    expect(useAIStore.getState().chatHistory.map((m) => m.response)).toEqual(['Old answer.']);
  });

  it('does not let background analysis supersede the question being answered', async () => {
    const question = deferred(analyzeVisionMock);
    const pending = useAIStore.getState().askScene('Mine?', FRAME);
    analyzeTrackingMock.mockResolvedValueOnce({ analysis: { text: 'Background.' } });
    await useAIStore.getState().analyzeTracking(undefined, { background: true });

    question.resolve({ text: 'My answer.' });

    await expect(pending).resolves.toBe(true);
    expect(useAIStore.getState().latestResponse?.response).toBe('My answer.');
  });
});

