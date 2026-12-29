import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  SPEECH_UNSUPPORTED_MESSAGE,
  isSpeechSupported,
  mapSpeechError,
  startDictation,
  type SpeechRecognitionConstructor,
  type SpeechRecognitionEventLike,
  type SpeechRecognitionLike,
} from '../speech';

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
  startError: Error | null = null;

  constructor() {
    FakeSpeechRecognition.instances.push(this);
  }

  start(): void {
    this.startCalls += 1;
    if (this.startError) {
      throw this.startError;
    }
  }

  stop(): void {
    this.stopCalls += 1;
  }
}

function installSpeech(name: 'SpeechRecognition' | 'webkitSpeechRecognition'): void {
  FakeSpeechRecognition.instances = [];
  Object.defineProperty(window, name, {
    value: FakeSpeechRecognition as unknown as SpeechRecognitionConstructor,
    configurable: true,
    writable: true,
  });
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

describe('speech adapter', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    delete (window as unknown as Record<string, unknown>).SpeechRecognition;
    delete (window as unknown as Record<string, unknown>).webkitSpeechRecognition;
  });

  it('reports unsupported and returns null when no recognition constructor exists', () => {
    expect(isSpeechSupported()).toBe(false);
    expect(startDictation({ onTranscript: vi.fn() })).toBeNull();
  });

  it('falls back to the webkit constructor when standard recognition is absent', () => {
    installSpeech('webkitSpeechRecognition');

    expect(isSpeechSupported()).toBe(true);
    const session = startDictation({ onTranscript: vi.fn() });
    expect(session).not.toBeNull();
    expect(FakeSpeechRecognition.instances).toHaveLength(1);
  });

  it('configures single-utterance recognition and forwards interim and final text', () => {
    installSpeech('SpeechRecognition');
    const onInterim = vi.fn();
    const onTranscript = vi.fn();

    const session = startDictation({ onInterim, onTranscript });
    const recognition = FakeSpeechRecognition.instances[0];

    expect(session).not.toBeNull();
    expect(recognition.continuous).toBe(false);
    expect(recognition.interimResults).toBe(true);
    expect(recognition.lang).toBeTruthy();
    expect(recognition.startCalls).toBe(1);

    recognition.onresult?.(resultEvent([{ transcript: '  what is ', isFinal: false }]));
    expect(onInterim).toHaveBeenCalledWith('what is');
    expect(onTranscript).not.toHaveBeenCalled();

    recognition.onresult?.(resultEvent([{ transcript: '  what is this?  ', isFinal: true }]));
    expect(onTranscript).toHaveBeenCalledWith('what is this?');
  });

  it('maps known speech errors to distinct human-readable messages', () => {
    expect(mapSpeechError('not-allowed')).toMatch(/permission/i);
    expect(mapSpeechError('service-not-allowed')).toMatch(/permission/i);
    expect(mapSpeechError('no-speech')).toMatch(/No speech/i);
    expect(mapSpeechError('network')).toMatch(/network/i);
    expect(mapSpeechError('audio-capture')).toMatch(/microphone/i);
    expect(mapSpeechError('unknown-code')).toMatch(/Voice input failed/i);
    expect(mapSpeechError('unknown-code')).not.toBe(mapSpeechError('network'));
  });

  it('reports mapped error events through the callback', () => {
    installSpeech('SpeechRecognition');
    const onError = vi.fn();
    startDictation({ onTranscript: vi.fn(), onError });

    FakeSpeechRecognition.instances[0].onerror?.({ error: 'not-allowed' });

    expect(onError).toHaveBeenCalledWith(mapSpeechError('not-allowed'));
    expect(SPEECH_UNSUPPORTED_MESSAGE).toMatch(/type your question/i);
  });

  it('calls onEnd once and stops the underlying recognition on session stop', () => {
    installSpeech('SpeechRecognition');
    const onEnd = vi.fn();
    const session = startDictation({ onTranscript: vi.fn(), onEnd });
    const recognition = FakeSpeechRecognition.instances[0];

    session?.stop();
    expect(recognition.stopCalls).toBe(1);

    recognition.onend?.();
    recognition.onend?.();
    expect(onEnd).toHaveBeenCalledTimes(1);

    session?.stop();
    expect(recognition.stopCalls).toBe(1);
  });

  it('reports a start failure without throwing', () => {
    installSpeech('SpeechRecognition');
    const onError = vi.fn();
    const onEnd = vi.fn();
    vi.spyOn(FakeSpeechRecognition.prototype, 'start').mockImplementation(() => {
      throw new Error('already started');
    });

    const session = startDictation({ onTranscript: vi.fn(), onError, onEnd });

    expect(session).not.toBeNull();
    expect(onError).toHaveBeenCalledWith(expect.stringMatching(/could not start/i));
    expect(onEnd).toHaveBeenCalledTimes(1);
    session?.stop();
  });
});
