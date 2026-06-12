import { useRef, useEffect, useCallback } from 'react';
import './ChatGPTWaveform.css';

interface ChatGPTWaveformProps {
  dataArray: Uint8Array;
  isActive: boolean;
  dotCount?: number;
}

export function ChatGPTWaveform({
  dataArray,
  isActive,
  dotCount = 32,
}: ChatGPTWaveformProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const animationRef = useRef<number | null>(null);
  const waveformBufferRef = useRef<number[]>([]);
  const lastUpdateRef = useRef<number>(0);
  const dataArrayRef = useRef<Uint8Array>(dataArray);

  // ✅ 用于平滑
  const smoothBufferRef = useRef<number[]>([]);

  // 保持 dataArrayRef 始终最新，避免动画循环因 dataArray 引用变化而频繁重建
  useEffect(() => {
    dataArrayRef.current = dataArray;
  }, [dataArray]);

  const lerp = (a: number, b: number, t: number) => {
    return a + (b - a) * t;
  };

  const updateWaveform = useCallback(() => {
    if (!isActive) {
      animationRef.current = requestAnimationFrame(updateWaveform);
      return;
    }

    const now = performance.now();
    const elapsed = now - lastUpdateRef.current;
    if (elapsed < 50) {
      animationRef.current = requestAnimationFrame(updateWaveform);
      return;
    }
    lastUpdateRef.current = now;

    const currentData = dataArrayRef.current;
    if (!currentData || currentData.length === 0) {
      animationRef.current = requestAnimationFrame(updateWaveform);
      return;
    }

    const dataLength = currentData.length;
    const step = Math.max(1, Math.floor(dataLength / dotCount));

    const centerValue = 128;

    // ✅ RMS + 灵敏度
    const maxDeviationSource = 50;

    const maxDeviation = 20;

    const newHeights: number[] = [];

    for (let i = 0; i < dotCount; i++) {
      const start = i * step;
      const end = Math.min(start + step, dataLength);

      // ✅ RMS 计算（更稳定）
      let sum = 0;
      for (let j = start; j < end; j++) {
        const diff = currentData[j] - centerValue;
        sum += diff * diff;
      }
      const rms = Math.sqrt(sum / (end - start));

      // 归一化
      const normalized = Math.min(1, rms / maxDeviationSource);

      const deviation = normalized * maxDeviation;

      const totalHeight = deviation * 2 + 2;

      newHeights.push(totalHeight);
    }

    // ✅ 平滑（核心优化）
    if (smoothBufferRef.current.length !== dotCount) {
      smoothBufferRef.current = newHeights;
    } else {
      for (let i = 0; i < dotCount; i++) {
        smoothBufferRef.current[i] = lerp(
          smoothBufferRef.current[i],
          newHeights[i],
          0.25 // 平滑系数（可调）
        );
      }
    }

    waveformBufferRef.current = smoothBufferRef.current;

    const dots = containerRef.current?.querySelectorAll('.waveform-dot');

    if (dots) {
      dots.forEach((dot, index) => {
        const height = waveformBufferRef.current[index] || 2;
        (dot as HTMLElement).style.height = `${height}px`;
      });
    }

    animationRef.current = requestAnimationFrame(updateWaveform);
  }, [isActive, dotCount]);

  useEffect(() => {
    if (!isActive) {
      waveformBufferRef.current = [];
      smoothBufferRef.current = [];
      lastUpdateRef.current = 0;

      if (animationRef.current) {
        cancelAnimationFrame(animationRef.current);
        animationRef.current = null;
      }
      return;
    }

    waveformBufferRef.current = Array(dotCount).fill(2);
    smoothBufferRef.current = Array(dotCount).fill(2);

    lastUpdateRef.current = 0;
    animationRef.current = requestAnimationFrame(updateWaveform);

    return () => {
      if (animationRef.current) {
        cancelAnimationFrame(animationRef.current);
        animationRef.current = null;
      }
    };
  }, [isActive, updateWaveform, dotCount]);

  if (!isActive) return null;

  return (
    <div className="chatgpt-waveform" ref={containerRef}>
      {Array.from({ length: dotCount }).map((_, index) => (
        <div
          key={index}
          className="waveform-dot"
          style={{
            height: '2px',
          }}
        />
      ))}
    </div>
  );
}