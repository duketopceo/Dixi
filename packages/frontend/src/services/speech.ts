export interface SpeechRecognitionAlternativeLike {
  transcript: string;
  confidence?: number;
}

export interface SpeechRecognitionResultLike {
  isFinal: boolean;
  length: number;
  [index: number]: SpeechRecognitionAlternativeLike;
}

export interface SpeechRecognitionEventLike {
  resultIndex: number;
  results: {
    length: number;
    [index: number]: SpeechRecognitionResultLike;
  };
}

export interface SpeechRecognitionErrorEventLike {
  error: string;
}

export interface SpeechRecognitionLike {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult: ((event: SpeechRecognitionEventLike) => void) | null;
  onerror: ((event: SpeechRecognitionErrorEventLike) => void) | null;
  onend: (() => void) | null;
  start(): void;
  stop(): void;
}

export interface SpeechRecognitionConstructor {
  new (): SpeechRecognitionLike;
}

export interface DictationCallbacks {
  onInterim?: (text: string) => void;
  onTranscript: (text: string) => void;
  onError?: (message: string) => void;
  onEnd?: () => void;
}

export interface DictationSession {
  stop(): void;
}

type SpeechWindow = Window & {
  SpeechRecognition?: SpeechRecognitionConstructor;
  webkitSpeechRecognition?: SpeechRecognitionConstructor;
};

export const SPEECH_UNSUPPORTED_MESSAGE =
  'Voice input is not supported in this browser. Type your question and press Enter.';

export function getSpeechRecognitionConstructor(): SpeechRecognitionConstructor | null {
  if (typeof window === 'undefined') {
    return null;
  }
  const speechWindow = window as SpeechWindow;
  return speechWindow.SpeechRecognition ?? speechWindow.webkitSpeechRecognition ?? null;
}

export function isSpeechSupported(): boolean {
  return getSpeechRecognitionConstructor() !== null;
}

export function mapSpeechError(code: string): string {
  switch (code) {
    case 'not-allowed':
    case 'service-not-allowed':
      return 'Microphone or speech recognition permission was denied. Allow microphone access or type your question instead.';
    case 'no-speech':
      return 'No speech was detected. Try again or type your question.';
    case 'network':
      return 'Speech recognition needs a network connection. Type your question instead.';
    case 'audio-capture':
      return 'No microphone was found. Type your question instead.';
    default:
      return 'Voice input failed. Type your question instead.';
  }
}

export function startDictation(callbacks: DictationCallbacks): DictationSession | null {
  const SpeechRecognitionCtor = getSpeechRecognitionConstructor();
  if (!SpeechRecognitionCtor) {
    return null;
  }

  const recognition = new SpeechRecognitionCtor();
  recognition.continuous = false;
  recognition.interimResults = true;
  recognition.lang = typeof navigator !== 'undefined' && navigator.language ? navigator.language : 'en-US';

  let isEnded = false;
  const finish = () => {
    if (isEnded) {
      return;
    }
    isEnded = true;
    callbacks.onEnd?.();
  };

  recognition.onresult = (event) => {
    const finalParts: string[] = [];
    const interimParts: string[] = [];
    for (let index = event.resultIndex; index < event.results.length; index += 1) {
      const result = event.results[index];
      const text = result?.[0]?.transcript?.trim() ?? '';
      if (!text) {
        continue;
      }
      if (result.isFinal) {
        finalParts.push(text);
      } else {
        interimParts.push(text);
      }
    }

    if (interimParts.length > 0) {
      callbacks.onInterim?.(interimParts.join(' '));
    }
    if (finalParts.length > 0) {
      callbacks.onTranscript(finalParts.join(' '));
    }
  };

  recognition.onerror = (event) => {
    callbacks.onError?.(mapSpeechError(event.error));
  };

  recognition.onend = finish;

  try {
    recognition.start();
  } catch {
    callbacks.onError?.('Voice input could not start. Type your question instead.');
    finish();
    return { stop: () => undefined };
  }

  return {
    stop: () => {
      if (isEnded) {
        return;
      }
      try {
        recognition.stop();
      } catch {
        // Recognition already stopped; avoid surfacing a browser-level error.
      }
    },
  };
}
