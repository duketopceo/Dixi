import React, { useState, useEffect, useRef, useCallback } from 'react';
import { useAIStore } from '../../store/aiStore';
import { useAppStore } from '../../app/appStore';
import { useVisionStore } from '../../vision/visionStore';
import { captureFrameDataUrl } from '../../vision/captureFrame';
import { browserTrackingSource } from '../../vision/browserTrackingSource';
import {
  SPEECH_UNSUPPORTED_MESSAGE,
  isSpeechSupported,
  startDictation,
  type DictationSession,
} from '../../services/speech';
import { usePinchHoldAsk } from '../../hooks/usePinchHoldAsk';
import './AIInputBar.css';

const VISION_DEFAULT_PROMPT = 'Describe what you see.';
const MAX_SCENE_PROMPT_LENGTH = 1000;
const CAMERA_NOT_READY_MESSAGE =
  "Camera frame isn't ready yet. Wait for the camera to start, then try again.";
const SCENE_FAILED_MESSAGE = 'Could not analyze the scene. Check the response and try again.';
const SCENE_PROMPT_TOO_LONG_MESSAGE =
  'Scene questions must be 1,000 characters or fewer. Shorten your question and try again.';
const TEXT_QUERY_FAILED_MESSAGE = 'Could not send the question. Check the backend and try again.';
const LISTENING_MESSAGE = 'Listening... Speak your question, or type below.';
const WAIT_MESSAGE = 'Still answering your last question. Wait for it to finish, then ask again.';

/** The launcher or calibration is in front of the ask bar. */
function isOverlayActive(): boolean {
  return useAppStore.getState().menuOpen || useVisionStore.getState().calibrating;
}

function isEditableEventTarget(target: EventTarget | null): boolean {
  const element = target as HTMLElement | null;
  if (!element || typeof element.tagName !== 'string') return false;
  return (
    element.tagName === 'INPUT' ||
    element.tagName === 'TEXTAREA' ||
    element.tagName === 'SELECT' ||
    element.isContentEditable
  );
}

const AIInputBar: React.FC = () => {
  usePinchHoldAsk();

  const askOpen = useAppStore((state) => state.askOpen);
  const askSource = useAppStore((state) => state.askSource);
  const menuOpen = useAppStore((state) => state.menuOpen);
  const calibrating = useVisionStore((state) => state.calibrating);

  const [input, setInput] = useState('');
  const [notice, setNotice] = useState<string | null>(null);
  const [isListening, setIsListening] = useState(false);
  const [refocusTick, setRefocusTick] = useState(0);

  const inputRef = useRef<HTMLInputElement>(null);
  const responseScrollRef = useRef<HTMLDivElement>(null);
  const autoAnalysisIntervalRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const dictationSessionRef = useRef<DictationSession | null>(null);
  const dictationTokenRef = useRef(0);
  const askSessionTokenRef = useRef(0);

  const {
    isProcessing,
    latestResponse,
    chatHistory,
    autoAnalysisEnabled,
    setAutoAnalysis,
    autoAnalysisInterval,
    getContextSummary,
  } = useAIStore();

  const speechSupported = isSpeechSupported();

  const stopDictation = useCallback(() => {
    dictationTokenRef.current += 1;
    const session = dictationSessionRef.current;
    dictationSessionRef.current = null;
    if (session) {
      session.stop();
    }
    setIsListening(false);
    setNotice((prev) => (prev === LISTENING_MESSAGE ? null : prev));
  }, []);

  const submitSceneQuestion = useCallback(
    async (rawPrompt: string, options?: { preserveDraft?: boolean }) => {
      const prompt = rawPrompt.trim();
      // Never capture a frame from behind an overlay.
      if (!prompt || isOverlayActive()) return;
      if (useAIStore.getState().isProcessing) {
        setNotice(WAIT_MESSAGE);
        return;
      }

      const preserveDraft = options?.preserveDraft === true;
      setNotice(null);
      if (Array.from(prompt).length > MAX_SCENE_PROMPT_LENGTH) {
        setNotice(SCENE_PROMPT_TOO_LONG_MESSAGE);
        return;
      }

      const sessionToken = askSessionTokenRef.current;
      let image: string | undefined;
      if (useVisionStore.getState().mode === 'browser') {
        const frame = captureFrameDataUrl(browserTrackingSource.videoElement);
        if (!frame) {
          setNotice(CAMERA_NOT_READY_MESSAGE);
          return;
        }
        image = frame;
      }

      const success = await useAIStore.getState().askScene(prompt, image);
      if (askSessionTokenRef.current !== sessionToken || !useAppStore.getState().askOpen) return;
      if (success === null) return;
      if (success) {
        if (!preserveDraft) {
          setInput('');
        }
        return;
      }

      if (!preserveDraft) {
        setInput(prompt);
        setRefocusTick((value) => value + 1);
      }
      setNotice(SCENE_FAILED_MESSAGE);
    },
    []
  );

  const submitTextQuery = useCallback(async (rawQuery: string) => {
    const query = rawQuery.trim();
    if (!query) return;
    if (useAIStore.getState().isProcessing) {
      setNotice(WAIT_MESSAGE);
      return;
    }

    const sessionToken = askSessionTokenRef.current;
    setNotice(null);
    setInput('');
    try {
      await useAIStore.getState().sendQueryWithTracking(query, true);
    } catch (error) {
      console.error('Failed to send query:', error);
      if (askSessionTokenRef.current !== sessionToken || !useAppStore.getState().askOpen) return;
      setInput(query);
      setNotice(TEXT_QUERY_FAILED_MESSAGE);
    }
  }, []);

  const startListening = useCallback(() => {
    if (dictationSessionRef.current || isOverlayActive()) return;
    if (useAIStore.getState().isProcessing) {
      setNotice(WAIT_MESSAGE);
      return;
    }
    setNotice(null);
    if (!isSpeechSupported()) {
      setNotice(SPEECH_UNSUPPORTED_MESSAGE);
      return;
    }

    const token = dictationTokenRef.current + 1;
    dictationTokenRef.current = token;

    const session = startDictation({
      onInterim: (text) => {
        if (dictationTokenRef.current !== token) return;
        setInput(text);
      },
      onTranscript: (text) => {
        if (dictationTokenRef.current !== token) return;
        const source = useAppStore.getState().askSource;
        stopDictation();
        setInput(text);
        if (source === 'gesture') {
          void submitSceneQuestion(text);
        } else {
          void submitTextQuery(text);
        }
      },
      onError: (message) => {
        if (dictationTokenRef.current !== token) return;
        stopDictation();
        setNotice(message);
      },
      onEnd: () => {
        if (dictationTokenRef.current !== token) return;
        dictationSessionRef.current = null;
        setIsListening(false);
        setNotice((prev) => (prev === LISTENING_MESSAGE ? null : prev));
      },
    });

    if (!session) {
      setNotice(SPEECH_UNSUPPORTED_MESSAGE);
      return;
    }

    // An error during start() invalidates the token before we get here.
    if (dictationTokenRef.current === token) {
      dictationSessionRef.current = session;
      setIsListening(true);
      setNotice(LISTENING_MESSAGE);
    }
  }, [stopDictation, submitSceneQuestion, submitTextQuery]);

  const toggleDictation = useCallback(() => {
    if (dictationSessionRef.current) {
      stopDictation();
    } else {
      startListening();
    }
  }, [startListening, stopDictation]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const app = useAppStore.getState();
      if (
        e.code === 'Space' &&
        !app.askOpen &&
        !app.menuOpen &&
        !useVisionStore.getState().calibrating &&
        !isEditableEventTarget(e.target)
      ) {
        e.preventDefault();
        app.openAsk('keyboard');
      }
      if (e.code === 'Escape' && app.askOpen) {
        askSessionTokenRef.current += 1;
        stopDictation();
        setInput('');
        setNotice(null);
        app.closeAsk();
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [stopDictation]);

  useEffect(() => {
    if (!askOpen) {
      askSessionTokenRef.current += 1;
      stopDictation();
      setInput('');
      setNotice(null);
      return;
    }

    setNotice(null);
    if (askSource === 'gesture') {
      if (isSpeechSupported()) {
        startListening();
      } else {
        setNotice(SPEECH_UNSUPPORTED_MESSAGE);
      }
    }

    return () => {
      askSessionTokenRef.current += 1;
      stopDictation();
    };
  }, [askOpen, askSource, startListening, stopDictation]);

  // Stop the microphone the moment an overlay covers the bar. Store
  // subscriptions run synchronously, so no transcript can slip in before a
  // re-render. Closing the overlay does not restart it; the mic button does.
  useEffect(() => {
    const stopIfCovered = () => {
      if (isOverlayActive()) stopDictation();
    };
    const unsubscribeApp = useAppStore.subscribe(stopIfCovered);
    const unsubscribeVision = useVisionStore.subscribe(stopIfCovered);
    return () => {
      unsubscribeApp();
      unsubscribeVision();
    };
  }, [stopDictation]);

  useEffect(() => {
    if (!isProcessing) {
      setNotice((prev) => (prev === WAIT_MESSAGE ? null : prev));
    }
  }, [isProcessing]);

  useEffect(() => {
    if (refocusTick > 0 && askOpen) {
      inputRef.current?.focus();
    }
  }, [refocusTick, askOpen]);

  // Auto-scroll response area to bottom when new response arrives
  useEffect(() => {
    if (responseScrollRef.current && latestResponse) {
      responseScrollRef.current.scrollTop = responseScrollRef.current.scrollHeight;
    }
  }, [latestResponse, chatHistory]);

  // Auto-analysis effect
  // Note: we use useAIStore.getState() inside the interval to avoid stale closures.
  useEffect(() => {
    if (autoAnalysisEnabled) {
      autoAnalysisIntervalRef.current = setInterval(() => {
        // The backend analyses a camera frame; skip while an overlay is in front.
        if (isOverlayActive()) return;
        useAIStore.getState().analyzeTracking(undefined, { background: true }).catch((error) => {
          console.error('Auto-analysis failed:', error);
        });
      }, autoAnalysisInterval);
    } else if (autoAnalysisIntervalRef.current) {
      clearInterval(autoAnalysisIntervalRef.current);
      autoAnalysisIntervalRef.current = null;
    }
    return () => {
      if (autoAnalysisIntervalRef.current) {
        clearInterval(autoAnalysisIntervalRef.current);
        autoAnalysisIntervalRef.current = null;
      }
    };
  }, [autoAnalysisEnabled, autoAnalysisInterval]);

  const submitCurrentInput = useCallback(async () => {
    const prompt = input.trim();
    if (!prompt || useAIStore.getState().isProcessing) return;
    stopDictation();
    if (useAppStore.getState().askSource === 'gesture') {
      await submitSceneQuestion(prompt);
    } else {
      await submitTextQuery(prompt);
    }
  }, [input, stopDictation, submitSceneQuestion, submitTextQuery]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    await submitCurrentInput();
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      void submitCurrentInput();
    }
  };

  const handleVisionAnalysis = async () => {
    if (useAIStore.getState().isProcessing) return;
    stopDictation();
    await submitSceneQuestion(VISION_DEFAULT_PROMPT, { preserveDraft: true });
  };

  const handleAnalyzeTracking = async () => {
    if (isOverlayActive() || useAIStore.getState().isProcessing) return;
    stopDictation();
    const sessionToken = askSessionTokenRef.current;
    setNotice(null);
    try {
      const applied = await useAIStore.getState().analyzeTracking(input.trim() || undefined);
      if (askSessionTokenRef.current !== sessionToken || !useAppStore.getState().askOpen) return;
      if (applied) setInput('');
    } catch (error) {
      console.error('Failed to analyze tracking:', error);
      if (askSessionTokenRef.current !== sessionToken || !useAppStore.getState().askOpen) return;
      setNotice(SCENE_FAILED_MESSAGE);
    }
  };

  const toggleAutoAnalysis = () => {
    setAutoAnalysis(!autoAnalysisEnabled, autoAnalysisInterval);
  };

  if (!askOpen) {
    if (menuOpen || calibrating) return null;
    return <div className="ai-input-hint">SPACE TO ASK</div>;
  }

  // Get query responses (user queries with AI responses)
  // chatHistory is ChatMessage[] with query/response structure
  const queryResponses = chatHistory.slice(-10); // Last 10 messages

  const contextSummary = getContextSummary();

  return (
    <div className="ai-input-container">
      {/* Context Summary */}
      {contextSummary !== 'No context available' && (
        <div className="ai-context-indicator">
          <span className="context-label">Context:</span>
          <span className="context-value">{contextSummary}</span>
        </div>
      )}

      {notice && (
        <div className="ai-input-notice" role="status" aria-live="polite">
          {notice}
        </div>
      )}

      {/* AI Response Area with Scrolling */}
      {(latestResponse || queryResponses.length > 0) && (
        <div className="ai-response-container" ref={responseScrollRef}>
          {queryResponses.map((msg, idx) => (
            <div key={msg.id || idx} className="ai-response-message">
              <div className="ai-response-user">
                <span className="ai-response-label">You:</span>
                <span className="ai-response-content">{msg.query}</span>
              </div>
              {msg.response && (
                <div className="ai-response-assistant">
                  <span className="ai-response-label">AI:</span>
                  <div className="ai-response-content-wrapper">
                    <div className="ai-response-content">{msg.response}</div>
                    {msg.metadata?.context && (
                      <div className="ai-response-metadata">
                        {msg.metadata.context.face && (
                          <span className="metadata-badge">👤 Face</span>
                        )}
                        {msg.metadata.context.gesture && (
                          <span className="metadata-badge">✋ Gesture</span>
                        )}
                        {msg.metadata.inferenceTime && (
                          <span className="metadata-badge">⏱️ {msg.metadata.inferenceTime}ms</span>
                        )}
                      </div>
                    )}
                  </div>
                </div>
              )}
            </div>
          ))}
          {latestResponse && (
            <div className={`ai-response-message ${latestResponse.analysisType || 'assistant'}`}>
              {latestResponse.query &&
                (latestResponse.analysisType === 'vision' || latestResponse.analysisType === 'error') && (
                  <div className="ai-response-user">
                    <span className="ai-response-label">You:</span>
                    <span className="ai-response-content">{latestResponse.query}</span>
                  </div>
                )}
              <div className="ai-response-assistant">
                <span className="ai-response-label">AI:</span>
                <div className="ai-response-content-wrapper">
                  <div className="ai-response-content">{latestResponse.response}</div>
                  {latestResponse.metadata && (
                    <div className="ai-response-metadata">
                      {latestResponse.metadata.context?.face && (
                        <span className="metadata-badge">👤 Face</span>
                      )}
                      {latestResponse.metadata.context?.gesture && (
                        <span className="metadata-badge">✋ Gesture</span>
                      )}
                      {latestResponse.metadata.inferenceTime && (
                        <span className="metadata-badge">⏱️ {latestResponse.metadata.inferenceTime}ms</span>
                      )}
                      {latestResponse.metadata.model && (
                        <span className="metadata-badge">🤖 {latestResponse.metadata.model}</span>
                      )}
                    </div>
                  )}
                </div>
              </div>
            </div>
          )}
        </div>
      )}

      {/* Input Bar */}
      <form onSubmit={handleSubmit} className="ai-input-bar">
        <div className="ai-input-wrapper">
          {speechSupported && (
            <button
              type="button"
              className={`ai-mic-button ${isListening ? 'active' : ''}`}
              onClick={toggleDictation}
              disabled={isProcessing && !isListening}
              aria-label={isListening ? 'Stop voice input' : 'Start voice input'}
              aria-pressed={isListening}
              title={isListening ? 'Stop voice input' : 'Start voice input'}
            >
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z" />
                <path d="M19 10v2a7 7 0 0 0-14 0v2" />
                <line x1="12" y1="22" x2="12" y2="18" />
              </svg>
            </button>
          )}
          <button
            type="button"
            className="ai-vision-button"
            onClick={handleVisionAnalysis}
            disabled={isProcessing}
            aria-label="Analyze what the camera sees"
            title="What do you see? (Vision AI)"
          >
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z" />
              <circle cx="12" cy="12" r="3" />
            </svg>
          </button>
          <button
            type="button"
            className={`ai-tracking-button ${autoAnalysisEnabled ? 'active' : ''}`}
            onClick={handleAnalyzeTracking}
            disabled={isProcessing}
            aria-label="Analyze current scene with tracking"
            title="Analyze current scene with tracking context"
          >
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <line x1="6" y1="20" x2="6" y2="12" />
              <line x1="12" y1="20" x2="12" y2="4" />
              <line x1="18" y1="20" x2="18" y2="9" />
            </svg>
          </button>
          <button
            type="button"
            className={`ai-auto-button ${autoAnalysisEnabled ? 'active' : ''}`}
            onClick={toggleAutoAnalysis}
            aria-label={`Auto-analysis: ${autoAnalysisEnabled ? 'ON' : 'OFF'}`}
            title={`Auto-analysis: ${autoAnalysisEnabled ? 'ON' : 'OFF'}`}
          >
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M21 12a9 9 0 0 1-15.5 6.3" />
              <path d="M3 12a9 9 0 0 1 15.5-6.3" />
              <path d="M18 2v4h-4" />
              <path d="M6 22v-4h4" />
            </svg>
          </button>
          <input
            ref={inputRef}
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Ask anything... (Press Enter to send)"
            autoFocus
            disabled={isProcessing}
          />
          {isProcessing && (
            <div className="ai-loading-indicator">
              <span className="loading-dot" />
            </div>
          )}
        </div>
      </form>
    </div>
  );
};

export default AIInputBar;
