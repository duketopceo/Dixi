import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import AIInputBar from '../AIInputBar';
import { useAIStore } from '../../../store/aiStore';
import { useAppStore } from '../../../app/appStore';
import { useVisionStore } from '../../../vision/visionStore';
import { useTrackingStore } from '../../../store/trackingStore';
import { useInteractionStore } from '../../../store/interactionStore';
import {
  mapSpeechError,
  SPEECH_UNSUPPORTED_MESSAGE,
  type SpeechRecognitionConstructor,
  type SpeechRecognitionEventLike,
  type SpeechRecognitionLike,
} from '../../../services/speech';

const mocks = vi.hoisted(() => ({
  captureFrameDataUrl: vi.fn(),
  sendAIQuery: vi.fn(),
  analyzeTracking: vi.fn(),
  analyzeVision: vi.fn(),
  videoElement: {} as unknown as HTMLVideoElement,
}));

vi.mock('../../../services/api', () => ({
  apiService: {
    sendAIQuery: mocks.sendAIQuery,
    analyzeTracking: mocks.analyzeTracking,
    analyzeVision: mocks.analyzeVision,
  },
}));

vi.mock('../../../vision/captureFrame', () => ({
  captureFrameDataUrl: mocks.captureFrameDataUrl,
}));

vi.mock('../../../vision/browserTrackingSource', () => ({
  browserTrackingSource: {
    videoElement: mocks.videoElement,
  },
}));

vi.mock('../../../hooks/usePinchHoldAsk', () => ({
  usePinchHoldAsk: vi.fn(),
}));

const FRAME = 'data:image/jpeg;base64,ZmFrZS1mcmFtZQ==';
const WAIT_MESSAGE = 'Still answering your last question. Wait for it to finish, then ask again.';

class FakeSpeechRecognition implements SpeechRecognitionLike {
  static instances: FakeSpeechRecognition[] = [];

  continuous = true;
  interimResults = false;
  lang = '';
  onresult: SpeechRecognitionLike['onresult'] = null;
  onerror: SpeechRecognitionLike['onerror'] = null;
  onend: SpeechRecognitionLike['onend'] = null;
  startCalls = 0;
  stopCalls = 0;

  constructor() {
    FakeSpeechRecognition.instances.push(this);
  }

  start(): void {
    this.startCalls += 1;
  }

  stop(): void {
    this.stopCalls += 1;
  }
}

function installSpeech(): void {
  FakeSpeechRecognition.instances = [];
  Object.defineProperty(window, 'SpeechRecognition', {
    value: FakeSpeechRecognition as unknown as SpeechRecognitionConstructor,
    configurable: true,
    writable: true,
  });
}

function removeSpeech(): void {
  delete (window as unknown as Record<string, unknown>).SpeechRecognition;
  delete (window as unknown as Record<string, unknown>).webkitSpeechRecognition;
}

function resultEvent(
  results: Array<{ transcript: string; isFinal: boolean }>,
  resultIndex = 0
): SpeechRecognitionEventLike {
  return {
    resultIndex,
    results: results.map((result) => ({
      isFinal: result.isFinal,
      length: 1,
      0: { transcript: result.transcript },
    })),
  };
}

function openGestureBar(): void {
  act(() => {
    useAppStore.getState().openAsk('gesture');
  });
}

function resetStores(): void {
  useAppStore.setState({
    askOpen: false,
    askSource: null,
    menuOpen: false,
    activeScene: 'shapes',
  });
  useAIStore.setState({
    latestResponse: null,
    responseHistory: [],
    chatHistory: [],
    isProcessing: false,
    isStreaming: false,
    streamingText: '',
    autoAnalysisEnabled: false,
    autoAnalysisInterval: 10000,
  });
  useVisionStore.setState({
    mode: 'browser',
    calibrating: false,
    status: 'idle',
    error: null,
  });
  useTrackingStore.setState({ currentTracking: null, trackingHistory: [] });
  useInteractionStore.getState().resetPinchOccupancy();
}

describe('AIInputBar', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    removeSpeech();
    resetStores();
    mocks.captureFrameDataUrl.mockReturnValue(FRAME);
    mocks.sendAIQuery.mockResolvedValue({ text: 'Text answer.', metadata: {} });
    mocks.analyzeTracking.mockResolvedValue({
      analysis: { text: 'Tracking answer.', metadata: {} },
      context: {},
    });
    mocks.analyzeVision.mockResolvedValue({
      text: 'A red cube on the wall.',
      metadata: { model: 'llava:7b' },
    });
  });

  afterEach(() => {
    removeSpeech();
    vi.restoreAllMocks();
  });

  it('opens from Space with keyboard source and keeps the existing text query workflow', async () => {
    render(<AIInputBar />);

    expect(screen.getByText('SPACE TO ASK')).toBeInTheDocument();
    fireEvent.keyDown(window, { code: 'Space' });

    expect(useAppStore.getState().askOpen).toBe(true);
    expect(useAppStore.getState().askSource).toBe('keyboard');

    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'Hello there' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(mocks.sendAIQuery).toHaveBeenCalledWith('Hello there', {}, expect.any(String));
    });
    expect(mocks.analyzeVision).not.toHaveBeenCalled();
    await waitFor(() => {
      expect(screen.getAllByText('Text answer.').length).toBeGreaterThan(0);
    });
    expect(screen.getAllByText('Hello there')).toHaveLength(1);
    expect(input).toHaveValue('');
  });

  it('keeps Space and the ask hint disabled while the launcher or calibration is active', () => {
    render(<AIInputBar />);

    act(() => {
      useAppStore.setState({ menuOpen: true });
    });
    expect(screen.queryByText('SPACE TO ASK')).toBeNull();
    fireEvent.keyDown(window, { code: 'Space' });
    expect(useAppStore.getState().askOpen).toBe(false);

    act(() => {
      useAppStore.setState({ menuOpen: false });
      useVisionStore.setState({ calibrating: true });
    });
    expect(screen.queryByText('SPACE TO ASK')).toBeNull();
    fireEvent.keyDown(window, { code: 'Space' });
    expect(useAppStore.getState().askOpen).toBe(false);

    act(() => {
      useVisionStore.setState({ calibrating: false });
    });
    expect(screen.getByText('SPACE TO ASK')).toBeInTheDocument();
    fireEvent.keyDown(window, { code: 'Space' });
    expect(useAppStore.getState().askOpen).toBe(true);
  });

  it('auto-starts dictation on gesture open and submits the final transcript with a browser frame', async () => {
    installSpeech();
    render(<AIInputBar />);

    openGestureBar();

    expect(FakeSpeechRecognition.instances).toHaveLength(1);
    const recognition = FakeSpeechRecognition.instances[0];
    expect(recognition.startCalls).toBe(1);
    expect(screen.getByText('Listening... Speak your question, or type below.')).toBeInTheDocument();
    expect(mocks.analyzeVision).not.toHaveBeenCalled();

    act(() => {
      recognition.onresult?.(resultEvent([{ transcript: 'what is', isFinal: false }]));
    });
    const input = screen.getByRole('textbox');
    expect(input).toHaveValue('what is');
    expect(mocks.captureFrameDataUrl).not.toHaveBeenCalled();

    act(() => {
      recognition.onresult?.(resultEvent([{ transcript: 'what is on the wall?', isFinal: true }]));
    });

    await waitFor(() => {
      expect(mocks.captureFrameDataUrl).toHaveBeenCalledWith(mocks.videoElement);
      expect(mocks.analyzeVision).toHaveBeenCalledWith('what is on the wall?', FRAME, expect.any(String));
    });
    expect(recognition.stopCalls).toBe(1);
    await waitFor(() => {
      expect(screen.getByText('A red cube on the wall.')).toBeInTheDocument();
    });
    expect(input).toHaveValue('');
  });

  it('shows the typed fallback for unsupported speech and keeps typed submission usable', async () => {
    render(<AIInputBar />);

    openGestureBar();

    expect(screen.getByText(SPEECH_UNSUPPORTED_MESSAGE)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /voice input/i })).toBeNull();

    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'What is that object?' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(mocks.analyzeVision).toHaveBeenCalledWith('What is that object?', FRAME, expect.any(String));
    });
    await waitFor(() => {
      expect(screen.getByText('A red cube on the wall.')).toBeInTheDocument();
    });
    expect(input).toHaveValue('');
  });

  it('shows the mapped speech error and still allows typed submission', async () => {
    installSpeech();
    render(<AIInputBar />);

    openGestureBar();
    const recognition = FakeSpeechRecognition.instances[0];

    act(() => {
      recognition.onerror?.({ error: 'not-allowed' });
    });

    expect(screen.getByText(mapSpeechError('not-allowed'))).toBeInTheDocument();
    expect(screen.queryByText(/Listening\.\.\./)).toBeNull();
    expect(screen.getByRole('button', { name: 'Start voice input' })).toBeInTheDocument();

    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'Read this label' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(mocks.analyzeVision).toHaveBeenCalledWith('Read this label', FRAME, expect.any(String));
    });
  });

  it('shows a camera-not-ready notice and sends nothing when frame capture returns null', async () => {
    mocks.captureFrameDataUrl.mockReturnValue(null);
    render(<AIInputBar />);

    openGestureBar();
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'What is this?' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(screen.getByText(/camera frame isn't ready yet/i)).toBeInTheDocument();
    });
    expect(mocks.captureFrameDataUrl).toHaveBeenCalledWith(mocks.videoElement);
    expect(mocks.analyzeVision).not.toHaveBeenCalled();
    expect(mocks.sendAIQuery).not.toHaveBeenCalled();
    expect(useAppStore.getState().askOpen).toBe(true);
    expect(screen.getByRole('textbox')).toHaveValue('What is this?');
  });

  it('submits the trimmed prompt with the browser frame on success and clears the input', async () => {
    render(<AIInputBar />);

    openGestureBar();
    expect(screen.getByText(SPEECH_UNSUPPORTED_MESSAGE)).toBeInTheDocument();

    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: '  What is on the table?  ' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(mocks.captureFrameDataUrl).toHaveBeenCalledWith(mocks.videoElement);
      expect(mocks.analyzeVision).toHaveBeenCalledWith('What is on the table?', FRAME, expect.any(String));
    });
    await waitFor(() => {
      expect(screen.getByText('A red cube on the wall.')).toBeInTheDocument();
    });
    const responseMessage = screen.getByText('A red cube on the wall.').closest('.ai-response-message');
    expect(responseMessage).not.toBeNull();
    expect(within(responseMessage as HTMLElement).getByText('What is on the table?')).toBeInTheDocument();
    expect(screen.queryByText(SPEECH_UNSUPPORTED_MESSAGE)).toBeNull();
    expect(input).toHaveValue('');
  });

  it('shows the listening prompt on gesture open and clears it on stop or speech end', () => {
    installSpeech();
    render(<AIInputBar />);

    openGestureBar();
    const prompt = 'Listening... Speak your question, or type below.';
    expect(screen.getByText(prompt)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Stop voice input' }));
    expect(screen.queryByText(prompt)).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Start voice input' }));
    expect(screen.getByText(prompt)).toBeInTheDocument();
    act(() => {
      FakeSpeechRecognition.instances[1].onend?.();
    });
    expect(screen.queryByText(prompt)).toBeNull();
  });

  it('restores the draft, shows an error notice, and focuses the input on failure', async () => {
    mocks.analyzeVision.mockRejectedValueOnce(new Error('Vision model not available\nstack'));
    render(<AIInputBar />);

    openGestureBar();
    const input = screen.getByRole('textbox');
    input.blur();
    expect(input).not.toHaveFocus();

    fireEvent.change(input, { target: { value: 'What is this?' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(
        screen.getByText('Could not analyze the scene. Check the response and try again.')
      ).toBeInTheDocument();
    });
    expect(input).toHaveValue('What is this?');
    expect(screen.getByText('Scene analysis failed: Vision model not available')).toBeInTheDocument();
    const errorMessage = screen
      .getByText('Scene analysis failed: Vision model not available')
      .closest('.ai-response-message');
    expect(errorMessage).not.toBeNull();
    expect(within(errorMessage as HTMLElement).getByText('What is this?')).toBeInTheDocument();
    await waitFor(() => {
      expect(input).toHaveFocus();
    });
  });

  it('captures a frame for the vision button in browser mode and omits the image in server mode', async () => {
    const { unmount } = render(<AIInputBar />);

    fireEvent.keyDown(window, { code: 'Space' });
    fireEvent.click(screen.getByRole('button', { name: 'Analyze what the camera sees' }));

    await waitFor(() => {
      expect(mocks.captureFrameDataUrl).toHaveBeenCalledWith(mocks.videoElement);
      expect(mocks.analyzeVision).toHaveBeenCalledWith('Describe what you see.', FRAME, expect.any(String));
    });
    await waitFor(() => {
      expect(screen.getByText('A red cube on the wall.')).toBeInTheDocument();
    });

    unmount();
    resetStores();
    vi.clearAllMocks();
    mocks.analyzeVision.mockResolvedValue({
      text: 'Server camera view.',
      metadata: {},
    });
    useVisionStore.setState({ mode: 'server' });

    render(<AIInputBar />);
    fireEvent.keyDown(window, { code: 'Space' });
    fireEvent.click(screen.getByRole('button', { name: 'Analyze what the camera sees' }));

    await waitFor(() => {
      expect(mocks.analyzeVision).toHaveBeenCalledWith('Describe what you see.', undefined, expect.any(String));
    });
    expect(mocks.captureFrameDataUrl).not.toHaveBeenCalled();
    await waitFor(() => {
      expect(screen.getByText('Server camera view.')).toBeInTheDocument();
    });
  });

  it('stops active dictation and clears the input and notice on Escape', async () => {
    installSpeech();
    mocks.captureFrameDataUrl.mockReturnValueOnce(null);
    render(<AIInputBar />);

    openGestureBar();
    const recognition = FakeSpeechRecognition.instances[0];
    act(() => {
      recognition.onresult?.(resultEvent([{ transcript: 'what is', isFinal: false }]));
    });
    expect(screen.getByRole('textbox')).toHaveValue('what is');

    fireEvent.click(screen.getByRole('button', { name: 'Analyze what the camera sees' }));
    await waitFor(() => {
      expect(screen.getByText(/camera frame isn't ready yet/i)).toBeInTheDocument();
    });
    expect(mocks.analyzeVision).not.toHaveBeenCalled();

    fireEvent.keyDown(window, { code: 'Escape' });

    expect(useAppStore.getState().askOpen).toBe(false);
    expect(recognition.stopCalls).toBe(1);
    expect(screen.getByText('SPACE TO ASK')).toBeInTheDocument();
    expect(screen.queryByRole('textbox')).toBeNull();

    fireEvent.keyDown(window, { code: 'Space' });
    expect(screen.getByRole('textbox')).toHaveValue('');
    expect(screen.queryByText(/camera frame isn't ready yet/i)).toBeNull();
  });

  it('rejects an overlong scene question before capture and preserves the draft', async () => {
    render(<AIInputBar />);
    openGestureBar();

    const input = screen.getByRole('textbox');
    const longQuestion = 'a'.repeat(1001);
    fireEvent.change(input, { target: { value: longQuestion } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(screen.getByText(/1,000 characters or fewer/i)).toBeInTheDocument();
    });
    expect(mocks.captureFrameDataUrl).not.toHaveBeenCalled();
    expect(mocks.analyzeVision).not.toHaveBeenCalled();
    expect(input).toHaveValue(longQuestion);
  });

  it('sends a scene question at the 1,000-character limit', async () => {
    render(<AIInputBar />);
    openGestureBar();

    const input = screen.getByRole('textbox');
    const allowedQuestion = 'b'.repeat(1000);
    fireEvent.change(input, { target: { value: allowedQuestion } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => {
      expect(mocks.analyzeVision).toHaveBeenCalledWith(allowedQuestion, FRAME, expect.any(String));
    });
    expect(mocks.captureFrameDataUrl).toHaveBeenCalledTimes(1);
  });

  it('stops active dictation when a typed scene question is manually submitted', async () => {
    installSpeech();
    render(<AIInputBar />);
    openGestureBar();

    const recognition = FakeSpeechRecognition.instances[0];
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'What is this?' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    expect(recognition.stopCalls).toBe(1);
    await waitFor(() => {
      expect(mocks.analyzeVision).toHaveBeenCalledWith('What is this?', FRAME, expect.any(String));
    });
  });

  it.each(['Analyze what the camera sees', 'Analyze current scene with tracking'])(
    'stops dictation and keeps the draft when "%s" is clicked',
    (name) => {
      installSpeech();
      mocks.analyzeVision.mockReturnValueOnce(new Promise(() => {}));
      mocks.analyzeTracking.mockReturnValueOnce(new Promise(() => {}));
      render(<AIInputBar />);
      openGestureBar();
      const recognition = FakeSpeechRecognition.instances[0];
      act(() => {
        recognition.onresult?.(resultEvent([{ transcript: 'what is', isFinal: false }]));
      });

      fireEvent.click(screen.getByRole('button', { name }));

      expect(recognition.stopCalls).toBe(1);
      expect(screen.getByRole('textbox')).toHaveValue('what is');
    }
  );

  it('ignores a scene response completion after Escape and reopen', async () => {
    let rejectRequest: (reason?: unknown) => void = () => undefined;
    mocks.analyzeVision.mockImplementationOnce(
      () => new Promise((_resolve, reject) => {
        rejectRequest = reject;
      })
    );
    render(<AIInputBar />);
    openGestureBar();

    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'Old scene question' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => {
      expect(mocks.analyzeVision).toHaveBeenCalledWith('Old scene question', FRAME, expect.any(String));
    });

    fireEvent.keyDown(window, { code: 'Escape' });
    fireEvent.keyDown(window, { code: 'Space' });
    const reopenedInput = screen.getByRole('textbox');

    await act(async () => {
      rejectRequest(new Error('late scene failure'));
      await Promise.resolve();
      await Promise.resolve();
    });
    await waitFor(() => {
      expect(useAIStore.getState().isProcessing).toBe(false);
    });

    expect(reopenedInput).toHaveValue('');
    expect(
      screen.queryByText('Could not analyze the scene. Check the response and try again.')
    ).toBeNull();
  });

  it('ignores a text query failure after Escape and reopen', async () => {
    let rejectRequest: (reason?: unknown) => void = () => undefined;
    mocks.sendAIQuery.mockImplementationOnce(
      () => new Promise((_resolve, reject) => {
        rejectRequest = reject;
      })
    );
    vi.spyOn(console, 'error').mockImplementation(() => {});
    render(<AIInputBar />);
    fireEvent.keyDown(window, { code: 'Space' });

    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'Old text question' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => {
      expect(mocks.sendAIQuery).toHaveBeenCalledWith('Old text question', {}, expect.any(String));
    });

    fireEvent.keyDown(window, { code: 'Escape' });
    fireEvent.keyDown(window, { code: 'Space' });
    const reopenedInput = screen.getByRole('textbox');

    await act(async () => {
      rejectRequest(new Error('late text failure'));
      await Promise.resolve();
      await Promise.resolve();
    });
    await waitFor(() => {
      expect(useAIStore.getState().isProcessing).toBe(false);
    });

    expect(reopenedInput).toHaveValue('');
    expect(
      screen.queryByText('Could not send the question. Check the backend and try again.')
    ).toBeNull();
  });

  it('ignores a tracking failure after Escape and reopen', async () => {
    let rejectRequest: (reason?: unknown) => void = () => undefined;
    mocks.analyzeTracking.mockImplementationOnce(
      () => new Promise((_resolve, reject) => {
        rejectRequest = reject;
      })
    );
    vi.spyOn(console, 'error').mockImplementation(() => {});
    render(<AIInputBar />);
    fireEvent.keyDown(window, { code: 'Space' });
    fireEvent.click(screen.getByRole('button', { name: 'Analyze current scene with tracking' }));
    expect(mocks.analyzeTracking).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { code: 'Escape' });
    fireEvent.keyDown(window, { code: 'Space' });

    await act(async () => {
      rejectRequest(new Error('late tracking failure'));
      await Promise.resolve();
      await Promise.resolve();
    });
    await waitFor(() => {
      expect(useAIStore.getState().isProcessing).toBe(false);
    });

    expect(
      screen.queryByText('Could not analyze the scene. Check the response and try again.')
    ).toBeNull();
  });

  it('toggles the mic button between starting and stopping dictation', () => {
    installSpeech();
    render(<AIInputBar />);

    fireEvent.keyDown(window, { code: 'Space' });

    const startButton = screen.getByRole('button', { name: 'Start voice input' });
    expect(startButton).toHaveAttribute('aria-pressed', 'false');

    fireEvent.click(startButton);

    expect(FakeSpeechRecognition.instances).toHaveLength(1);
    expect(FakeSpeechRecognition.instances[0].startCalls).toBe(1);
    const stopButton = screen.getByRole('button', { name: 'Stop voice input' });
    expect(stopButton).toHaveAttribute('aria-pressed', 'true');
    expect(stopButton.className).toContain('active');

    fireEvent.click(stopButton);

    expect(FakeSpeechRecognition.instances[0].stopCalls).toBe(1);
    const restartedButton = screen.getByRole('button', { name: 'Start voice input' });
    expect(restartedButton).toHaveAttribute('aria-pressed', 'false');
    expect(restartedButton.className).not.toContain('active');
  });

  it.each([
    ['the menu', () => useAppStore.setState({ menuOpen: true }), () => useAppStore.setState({ menuOpen: false })],
    ['calibration', () => useVisionStore.setState({ calibrating: true }), () => useVisionStore.setState({ calibrating: false })],
  ])('stops dictation and sends no frame while %s covers the ask bar', async (_name, cover, uncover) => {
    installSpeech();
    render(<AIInputBar />);
    openGestureBar();
    const recognition = FakeSpeechRecognition.instances[0];
    const input = screen.getByRole('textbox');
    act(() => {
      recognition.onresult?.(resultEvent([{ transcript: 'what is', isFinal: false }]));
    });

    act(() => {
      cover();
    });
    expect(recognition.stopCalls).toBe(1);
    expect(screen.queryByText(/Listening\.\.\./)).toBeNull();

    // A late final transcript, then every manual way in.
    await act(async () => {
      recognition.onresult?.(resultEvent([{ transcript: 'what is on the wall?', isFinal: true }]));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Start voice input' }));
    });
    await act(async () => {
      fireEvent.keyDown(input, { key: 'Enter' });
    });
    await act(async () => {
      fireEvent.submit(input.closest('form') as HTMLFormElement);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Analyze what the camera sees' }));
    });

    expect(FakeSpeechRecognition.instances).toHaveLength(1);
    expect(mocks.captureFrameDataUrl).not.toHaveBeenCalled();
    expect(mocks.analyzeVision).not.toHaveBeenCalled();

    // Closing the overlay keeps the draft and leaves the microphone off.
    act(() => {
      uncover();
    });
    expect(FakeSpeechRecognition.instances).toHaveLength(1);
    expect(input).toHaveValue('what is');
    expect(screen.getByRole('button', { name: 'Start voice input' })).toBeInTheDocument();
  });

  it('waits instead of starting the microphone when reopened with a question pending', async () => {
    installSpeech();
    let resolveRequest: (value: unknown) => void = () => undefined;
    mocks.analyzeVision.mockImplementationOnce(
      () => new Promise((resolve) => {
        resolveRequest = resolve;
      })
    );
    render(<AIInputBar />);
    openGestureBar();
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'First question' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.keyDown(window, { code: 'Escape' });

    openGestureBar();

    expect(FakeSpeechRecognition.instances).toHaveLength(1);
    expect(screen.getByText(WAIT_MESSAGE)).toBeInTheDocument();

    await act(async () => {
      resolveRequest({ text: 'First answer.' });
    });
    await waitFor(() => {
      expect(screen.queryByText(WAIT_MESSAGE)).toBeNull();
    });
    expect(FakeSpeechRecognition.instances).toHaveLength(1);
  });

  it.each(['gesture', 'keyboard'] as const)(
    'keeps the %s transcript as a draft if a request started while listening',
    async (source) => {
      installSpeech();
      render(<AIInputBar />);
      act(() => {
        useAppStore.getState().openAsk(source);
      });
      if (source === 'keyboard') {
        fireEvent.click(screen.getByRole('button', { name: 'Start voice input' }));
      }
      const recognition = FakeSpeechRecognition.instances[0];
      act(() => {
        useAIStore.setState({ isProcessing: true });
      });

      await act(async () => {
        recognition.onresult?.(resultEvent([{ transcript: 'and now?', isFinal: true }]));
      });

      expect(screen.getByRole('textbox')).toHaveValue('and now?');
      expect(screen.getByText(WAIT_MESSAGE)).toBeInTheDocument();
      expect(mocks.captureFrameDataUrl).not.toHaveBeenCalled();
      expect(mocks.analyzeVision).not.toHaveBeenCalled();
      expect(mocks.sendAIQuery).not.toHaveBeenCalled();

      act(() => {
        useAIStore.setState({ isProcessing: false });
      });
      expect(screen.queryByText(WAIT_MESSAGE)).toBeNull();
      expect(screen.getByRole('textbox')).toHaveValue('and now?');
    }
  );

  it('lets the mic button stop a running dictation while a request is pending', () => {
    installSpeech();
    render(<AIInputBar />);
    openGestureBar();
    act(() => {
      useAIStore.setState({ isProcessing: true });
    });

    const stopButton = screen.getByRole('button', { name: 'Stop voice input' });
    expect(stopButton).toBeEnabled();
    fireEvent.click(stopButton);

    expect(FakeSpeechRecognition.instances[0].stopCalls).toBe(1);
    expect(screen.getByRole('button', { name: 'Start voice input' })).toBeDisabled();
  });

  it.each([
    ['the menu', () => useAppStore.setState({ menuOpen: true }), () => useAppStore.setState({ menuOpen: false })],
    ['calibration', () => useVisionStore.setState({ calibrating: true }), () => useVisionStore.setState({ calibrating: false })],
  ])('runs no tracking frame analysis while %s covers the ask bar', async (_name, cover, uncover) => {
    vi.useFakeTimers();
    try {
      useAIStore.setState({ autoAnalysisEnabled: true, autoAnalysisInterval: 1000 });
      render(<AIInputBar />);
      openGestureBar();
      act(() => {
        cover();
      });

      await act(async () => {
        fireEvent.click(screen.getByRole('button', { name: 'Analyze current scene with tracking' }));
        await vi.advanceTimersByTimeAsync(3000);
      });
      expect(mocks.analyzeTracking).not.toHaveBeenCalled();

      await act(async () => {
        uncover();
        await vi.advanceTimersByTimeAsync(1000);
      });
      expect(mocks.analyzeTracking).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });
});

