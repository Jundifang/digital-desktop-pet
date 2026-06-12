import { useEffect, useRef, useState } from 'react';

interface AudioPlayerProps {
  sampleRate?: number;
  channels?: number;
}

export function AudioPlayer({ sampleRate = 22050, channels = 1 }: AudioPlayerProps) {
  const audioContextRef = useRef<AudioContext | null>(null);
  const sourceNodeRef = useRef<AudioBufferSourceNode | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [isInitialized, setIsInitialized] = useState(false);

  useEffect(() => {
    const initAudioContext = async () => {
      try {
        const AudioContextClass = window.AudioContext || (window as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
        if (!AudioContextClass) {
          throw new Error('AudioContext not supported');
        }
        const audioContext = new AudioContextClass({
          sampleRate: sampleRate,
        });
        
        audioContextRef.current = audioContext;
        setIsInitialized(true);
        
        console.log('AudioContext initialized:', {
          sampleRate: audioContext.sampleRate,
          state: audioContext.state,
        });
      } catch (error) {
        console.error('Failed to initialize AudioContext:', error);
      }
    };

    initAudioContext();

    return () => {
      if (audioContextRef.current) {
        audioContextRef.current.close();
      }
      if (sourceNodeRef.current) {
        sourceNodeRef.current.disconnect();
      }
    };
  }, [sampleRate]);

  useEffect(() => {
    const handleTtsAudioChunk = (event: CustomEvent<Uint8Array>) => {
      if (!audioContextRef.current || !isInitialized) {
        console.warn('AudioContext not initialized');
        return;
      }

      const audioData = event.detail;
      const audioContext = audioContextRef.current;

      if (audioContext.state === 'suspended') {
        audioContext.resume();
      }

      try {
        const samples = new Int16Array(audioData.buffer);
        const float32Samples = new Float32Array(samples.length);
        
        for (let i = 0; i < samples.length; i++) {
          float32Samples[i] = samples[i] / 32768.0;
        }

        const audioBuffer = audioContext.createBuffer(channels, samples.length, sampleRate);
        
        for (let channel = 0; channel < channels; channel++) {
          const channelData = audioBuffer.getChannelData(channel);
          channelData.set(float32Samples);
        }

        const sourceNode = audioContext.createBufferSource();
        sourceNode.buffer = audioBuffer;
        
        sourceNode.connect(audioContext.destination);
        sourceNode.start();
        
        setIsPlaying(true);
        
        sourceNode.onended = () => {
          setIsPlaying(false);
        };
        
        if (sourceNodeRef.current) {
          sourceNodeRef.current.disconnect();
        }
        sourceNodeRef.current = sourceNode;
        
        console.log('Audio chunk played:', {
          samples: samples.length,
          duration: samples.length / sampleRate,
        });
      } catch (error) {
        console.error('Failed to play audio chunk:', error);
      }
    };

    const handleTtsEnd = () => {
      console.log('TTS ended');
      setIsPlaying(false);
    };

    const handleTtsError = (event: CustomEvent<string>) => {
      console.error('TTS error:', event.detail);
      setIsPlaying(false);
    };

    window.addEventListener('tts-audio-chunk', handleTtsAudioChunk as EventListener);
    window.addEventListener('tts-end', handleTtsEnd as EventListener);
    window.addEventListener('tts-error', handleTtsError as EventListener);

    return () => {
      window.removeEventListener('tts-audio-chunk', handleTtsAudioChunk as EventListener);
      window.removeEventListener('tts-end', handleTtsEnd as EventListener);
      window.removeEventListener('tts-error', handleTtsError as EventListener);
    };
  }, [isInitialized, sampleRate, channels]);

  return (
    <div className="audio-player">
      <div className="audio-status">
        <span className={`status-indicator ${isInitialized ? 'initialized' : 'not-initialized'}`}>
          {isInitialized ? '●' : '○'}
        </span>
        <span className="status-text">
          {isInitialized ? '音频已就绪' : '音频未初始化'}
        </span>
        {isPlaying && (
          <span className="playing-indicator">
            <span className="playing-dot">●</span>
            播放中
          </span>
        )}
      </div>
    </div>
  );
}
