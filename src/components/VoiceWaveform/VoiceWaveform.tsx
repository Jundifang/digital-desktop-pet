import { useRef, useEffect } from 'react';
import './VoiceWaveform.css';

interface VoiceWaveformProps {
  dataArray: Uint8Array;
  isActive: boolean;
  barCount?: number;
}

export function VoiceWaveform({ dataArray, isActive, barCount = 8 }: VoiceWaveformProps) {
  const barsRef = useRef<HTMLDivElement>(null);
  const animationRef = useRef<number | null>(null);
  const currentHeightsRef = useRef<number[]>([]);

  useEffect(() => {
    if (!isActive) {
      currentHeightsRef.current = [];
      if (animationRef.current) {
        cancelAnimationFrame(animationRef.current);
      }
      return;
    }

    const bars = barsRef.current?.querySelectorAll('.waveform-bar');
    if (!bars || !dataArray || dataArray.length === 0) return;

    const dataLength = dataArray.length;
    const step = Math.max(1, Math.floor(dataLength / barCount));

    const animate = () => {
      const newHeights: number[] = [];

      bars.forEach((bar, index) => {
        let sum = 0;
        let count = 0;
        for (let i = index * step; i < Math.min((index + 1) * step, dataLength); i++) {
          sum += dataArray[i];
          count++;
        }
        const average = count > 0 ? sum / count : 0;
        const normalizedValue = average / 255;
        const targetHeight = normalizedValue * 80 + 5;

        const currentHeight = currentHeightsRef.current[index] || 5;
        const diff = targetHeight - currentHeight;
        const newHeight = currentHeight + diff * 0.5;

        newHeights[index] = newHeight;
        (bar as HTMLElement).style.height = `${newHeight}%`;
      });

      currentHeightsRef.current = newHeights;
      animationRef.current = requestAnimationFrame(animate);
    };

    animate();

    return () => {
      if (animationRef.current) {
        cancelAnimationFrame(animationRef.current);
      }
    };
  }, [isActive, dataArray, barCount]);

  if (!isActive) {
    return null;
  }

  return (
    <div className="voice-waveform" ref={barsRef}>
      {Array.from({ length: barCount }).map((_, index) => (
        <div
          key={index}
          className="waveform-bar"
          style={{
            height: '5%',
            animationDelay: `${index * 50}ms`,
          }}
        />
      ))}
    </div>
  );
}
