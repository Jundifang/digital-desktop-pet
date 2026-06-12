import { useState, useRef, useCallback, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { Mic, Square, Loader2 } from 'lucide-react';
import './VoiceInput.css';

interface TranscriptEvent {
  text: string;
  is_final: boolean;
}

interface VoiceInputProps {
  onTextReceived: (text: string) => void;
  onStatusChange?: (status: 'idle' | 'recording' | 'finalizing' | 'error') => void;
  onError?: (error: string) => void;
  onVolumeChange?: (dataArray: Uint8Array) => void;
}

export function VoiceInput({ onTextReceived, onStatusChange, onError, onVolumeChange }: VoiceInputProps) {
  const [status, setStatus] = useState<'idle' | 'recording' | 'finalizing' | 'error'>('idle');

  const mediaStreamRef = useRef<MediaStream | null>(null);
  const audioContextRef = useRef<AudioContext | null>(null);
  const analyserRef = useRef<AnalyserNode | null>(null);
  const processorRef = useRef<ScriptProcessorNode | null>(null);
  const audioBufferRef = useRef<Float32Array[]>([]);
  const isRecordingRef = useRef(false);
  const totalSamplesRef = useRef(0);
  const animationFrameRef = useRef<number | null>(null);
  const unlistenRef = useRef<UnlistenFn | null>(null);
  const unlistenFinalizingRef = useRef<UnlistenFn | null>(null);
  const unlistenCompleteRef = useRef<UnlistenFn | null>(null);
  const timeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const sendIntervalRef = useRef<ReturnType<typeof setInterval> | null>(null);

  const AUDIO_SEND_INTERVAL = 300;
  const RECORDING_TIMEOUT_MS = 30000;

  const cleanup = useCallback(() => {
    isRecordingRef.current = false;

    if (animationFrameRef.current) {
      cancelAnimationFrame(animationFrameRef.current);
      animationFrameRef.current = null;
    }

    if (timeoutRef.current) {
      clearTimeout(timeoutRef.current);
      timeoutRef.current = null;
    }

    if (sendIntervalRef.current) {
      clearInterval(sendIntervalRef.current);
      sendIntervalRef.current = null;
    }

    if (processorRef.current) {
      processorRef.current.disconnect();
      processorRef.current = null;
    }

    if (analyserRef.current) {
      analyserRef.current.disconnect();
      analyserRef.current = null;
    }

    if (audioContextRef.current) {
      void audioContextRef.current.close();
      audioContextRef.current = null;
    }

    if (mediaStreamRef.current) {
      mediaStreamRef.current.getTracks().forEach(track => track.stop());
      mediaStreamRef.current = null;
    }

    audioBufferRef.current = [];
    totalSamplesRef.current = 0;
  }, []);

  const stopRecording = useCallback(async () => {
    console.log('[前端] stopRecording 开始');

    if (sendIntervalRef.current) {
      clearInterval(sendIntervalRef.current);
      sendIntervalRef.current = null;
    }

    cleanup();

    invoke('stop_stt_pipeline').then(() => {
      console.log('[前端] stop_stt_pipeline 成功');
    }).catch((error) => {
      console.error('停止STT管道失败:', error);
    });
  }, [cleanup]);

  const updateVolume = useCallback(() => {
    if (analyserRef.current && isRecordingRef.current) {
      const dataArray = new Uint8Array(analyserRef.current.frequencyBinCount);
      analyserRef.current.getByteTimeDomainData(dataArray);

      const min = Math.min(...dataArray);
      const max = Math.max(...dataArray);
      const avg = dataArray.reduce((a, b) => a + b, 0) / dataArray.length;
      console.log('[前端] 波形数据: min=', min, 'max=', max, 'avg=', avg.toFixed(2));

      onVolumeChange?.(dataArray);
    }
    if (isRecordingRef.current) {
      animationFrameRef.current = requestAnimationFrame(updateVolume);
    }
  }, [onVolumeChange]);

  const startRecording = useCallback(async () => {
    console.log('[前端] startRecording 开始');
    try {
      setStatus('recording');
      onStatusChange?.('recording');

      const stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          sampleRate: 16000,
          channelCount: 1,
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
        },
      });

      console.log('[前端] 麦克风获取成功');
      isRecordingRef.current = true;
      mediaStreamRef.current = stream;

      const AudioContextClass = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      const audioContext = new AudioContextClass({ sampleRate: 16000 });
      audioContextRef.current = audioContext;

      const analyser = audioContext.createAnalyser();
      analyser.fftSize = 256;
      analyser.smoothingTimeConstant = 0.8;
      analyserRef.current = analyser;

      const source = audioContext.createMediaStreamSource(stream);
      source.connect(analyser);

      const bufferSize = 4096;
      const processor = audioContext.createScriptProcessor(bufferSize, 1, 1);
      processorRef.current = processor;

      processor.onaudioprocess = (event) => {
        const inputData = event.inputBuffer.getChannelData(0);
        audioBufferRef.current.push(new Float32Array(inputData));
        totalSamplesRef.current += inputData.length;
        console.log('[前端] 收到音频:', inputData.length, '样本, 累计:', totalSamplesRef.current);
      };

      source.connect(processor);
      processor.connect(audioContext.destination);

      audioBufferRef.current = [];
      totalSamplesRef.current = 0;

      console.log('[前端] start_stt_pipeline 调用');
      invoke('start_stt_pipeline').then(() => {
        console.log('[前端] start_stt_pipeline 成功');
      }).catch((error) => {
        console.error('[前端] start_stt_pipeline 失败:', error);
      });

      sendIntervalRef.current = setInterval(async () => {
        console.log('[前端] sendInterval 触发, 累计样本:', totalSamplesRef.current);
        if (audioBufferRef.current.length === 0 || totalSamplesRef.current === 0) {
          return;
        }

        const combinedBuffer = new Float32Array(totalSamplesRef.current);
        let offset = 0;
        for (const chunk of audioBufferRef.current) {
          combinedBuffer.set(chunk, offset);
          offset += chunk.length;
        }

        const int16Array = new Int16Array(combinedBuffer.length);
        for (let i = 0; i < combinedBuffer.length; i++) {
          const sample = Math.max(-1, Math.min(1, combinedBuffer[i]));
          int16Array[i] = sample < 0 ? sample * 0x8000 : sample * 0x7FFF;
        }

        console.log('[前端] 发送音频:', int16Array.length, '样本');

        invoke('process_audio_chunk', {
          audioData: Array.from(int16Array),
          sampleRate: 16000,
        }).then(() => {
          console.log('[前端] process_audio_chunk 成功');
        }).catch((error) => {
          console.error('[前端] process_audio_chunk 失败:', error);
        });

        audioBufferRef.current = [];
        totalSamplesRef.current = 0;

        if (timeoutRef.current) {
          clearTimeout(timeoutRef.current);
        }
        timeoutRef.current = setTimeout(() => {
          console.warn('录音超时，自动停止');
          void stopRecording();
        }, RECORDING_TIMEOUT_MS);
      }, AUDIO_SEND_INTERVAL);

      updateVolume();

    } catch (error) {
      console.error('启动录音失败:', error);
      cleanup();
      setStatus('error');
      onStatusChange?.('error');
      onError?.(`启动录音失败: ${String(error)}`);
    }
  }, [cleanup, onStatusChange, onError, updateVolume, stopRecording]);

  const handleClick = useCallback(() => {
    console.log('[前端] handleClick 被调用, 当前状态:', status);
    if (status === 'recording') {
      void stopRecording();
    } else if (status === 'idle') {
      void startRecording();
    }
  }, [status, startRecording, stopRecording]);

  useEffect(() => {
    const setupListeners = async () => {
      unlistenRef.current = await listen<TranscriptEvent>('stt-transcript', (event) => {
        const { text, is_final } = event.payload;
        if (text && text.trim()) {
          onTextReceived(text.trim());
        }
      });

      unlistenFinalizingRef.current = await listen('stt-finalizing', () => {
        setStatus('finalizing');
        onStatusChange?.('finalizing');
      });

      unlistenCompleteRef.current = await listen('stt-complete', () => {
        setStatus('idle');
        onStatusChange?.('idle');
      });
    };

    void setupListeners();

    return () => {
      unlistenRef.current?.();
      unlistenFinalizingRef.current?.();
      unlistenCompleteRef.current?.();
      cleanup();
    };
  }, [onTextReceived, onStatusChange, cleanup]);

  return (
    <button
      className={`voice-input-icon-btn ${status}`}
      onClick={handleClick}
      disabled={status === 'finalizing'}
      title={status === 'recording' ? '停止录音' : '开始语音输入'}
      aria-label={status === 'recording' ? '停止录音' : '开始语音输入'}
    >
      {status === 'finalizing' ? (
        <Loader2 size={18} className="voice-icon-loading" />
      ) : status === 'recording' ? (
        <Square size={18} className="voice-icon-stop" />
      ) : (
        <Mic size={18} className="voice-icon-mic" />
      )}
    </button>
  );
}
