import { invoke } from '@tauri-apps/api/core';

/**
 * TTS播放状态
 */
export type TTSStatus = 'idle' | 'loading' | 'playing' | 'paused' | 'error';

/**
 * TTS配置选项
 */
export interface TTSOptions {
  /** 语音ID */
  voice?: string;
  /** 语速 (0.5 - 2.0) */
  speed?: number;
  /** 音量 (0.0 - 1.0) */
  volume?: number;
  /** 音调 (0.5 - 2.0) */
  pitch?: number;
}

/**
 * TTS播放状态回调
 */
export interface TTSCallbacks {
  onStatusChange?: (status: TTSStatus, messageId?: string) => void;
  onError?: (error: string, messageId?: string) => void;
  onComplete?: (messageId?: string) => void;
}

/**
 * TTS服务类
 * 处理文本转语音功能
 */
class TTSService {
  private currentAudio: HTMLAudioElement | null = null;
  private status: TTSStatus = 'idle';
  private callbacks: TTSCallbacks = {};
  private textQueue: string[] = [];
  private isProcessingQueue = false;
  private currentMessageId: string | null = null;

  /**
   * 设置回调函数
   */
  setCallbacks(callbacks: TTSCallbacks): void {
    this.callbacks = { ...this.callbacks, ...callbacks };
  }

  /**
   * 清空回调函数
   */
  clearCallbacks(): void {
    this.callbacks = {};
  }

  /**
   * 获取当前状态
   */
  getStatus(): TTSStatus {
    return this.status;
  }

  /**
   * 播放文本
   * @param text 要播放的文本
   * @param options TTS选项
   * @param messageId 消息ID（用于状态回调）
   * @returns Promise<void>
   */
  async play(text: string, options: TTSOptions = {}, messageId?: string): Promise<void> {
    if (!text.trim()) {
      this.handleError('文本内容为空');
      return;
    }

    this.currentMessageId = messageId || null;

    // 如果正在播放，先停止
    if (this.status === 'playing') {
      this.stop();
    }

    this.updateStatus('loading');

    try {
      // 将长文本分段处理
      const segments = this.segmentText(text);
      this.textQueue = segments;

      // 开始播放队列
      await this.processQueue(options);
    } catch (error) {
      const errorMessage = error instanceof Error ? error.message : 'TTS播放失败';
      this.handleError(errorMessage);
    }
  }

  /**
   * 停止播放
   */
  stop(): void {
    if (this.currentAudio) {
      this.currentAudio.pause();
      this.currentAudio.currentTime = 0;
      this.currentAudio = null;
    }
    this.textQueue = [];
    this.isProcessingQueue = false;
    this.currentMessageId = null;
    this.updateStatus('idle');
  }

  /**
   * 暂停播放
   */
  pause(): void {
    if (this.currentAudio && this.status === 'playing') {
      this.currentAudio.pause();
      this.updateStatus('paused');
    }
  }

  /**
   * 恢复播放
   */
  resume(): void {
    if (this.currentAudio && this.status === 'paused') {
      this.currentAudio.play().catch(error => {
        this.handleError(error instanceof Error ? error.message : '恢复播放失败');
      });
      this.updateStatus('playing');
    }
  }

  /**
   * 切换播放/停止状态
   * @param text 要播放的文本
   * @param options TTS选项
   * @param messageId 消息ID（用于状态回调）
   * @returns Promise<boolean> 是否开始播放
   */
  async toggle(text: string, options: TTSOptions = {}, messageId?: string): Promise<boolean> {
    if (this.status === 'playing' || this.status === 'loading') {
      this.stop();
      return false;
    } else {
      await this.play(text, options, messageId);
      return true;
    }
  }

  /**
   * 分段处理长文本
   * @param text 原始文本
   * @returns 分段后的文本数组
   */
  private segmentText(text: string): string[] {
    const maxLength = 200; // 每段最大字符数
    const segments: string[] = [];
    
    // 按句子分割
    const sentences = text.split(/([。！？.!?\n]+)/);
    let currentSegment = '';

    for (let i = 0; i < sentences.length; i++) {
      const sentence = sentences[i];
      
      if (!sentence.trim()) continue;

      // 如果当前句子加上已有内容超过限制，先保存当前段
      if (currentSegment.length + sentence.length > maxLength && currentSegment.length > 0) {
        segments.push(currentSegment.trim());
        currentSegment = '';
      }

      currentSegment += sentence;

      // 如果当前段已经很长，保存并开始新段
      if (currentSegment.length >= maxLength) {
        segments.push(currentSegment.trim());
        currentSegment = '';
      }
    }

    // 保存最后一段
    if (currentSegment.trim()) {
      segments.push(currentSegment.trim());
    }

    // 如果没有分段，直接返回原文
    return segments.length > 0 ? segments : [text];
  }

  /**
   * 处理播放队列
   */
  private async processQueue(options: TTSOptions): Promise<void> {
    if (this.isProcessingQueue || this.textQueue.length === 0) {
      return;
    }

    this.isProcessingQueue = true;
    this.updateStatus('playing');

    while (this.textQueue.length > 0 && this.status !== 'idle') {
      const segment = this.textQueue.shift();
      if (!segment) continue;

      try {
        await this.playSegment(segment, options);
      } catch (error) {
        // 单段失败继续播放下一段
        console.error('TTS段落播放失败:', error);
      }
    }

    this.isProcessingQueue = false;

    if (this.status !== 'idle' && this.status !== 'error') {
      this.updateStatus('idle');
      this.callbacks.onComplete?.(this.currentMessageId || undefined);
    }
  }

  /**
   * 播放单个段落
   */
  private async playSegment(text: string, options: TTSOptions): Promise<void> {
    return new Promise((resolve, reject) => {
      this.updateStatus('loading');

      invoke<string>('tts_synthesize', {
        text,
        options: {
          voice: options.voice || 'default',
          speed: options.speed ?? 1.0,
          volume: options.volume ?? 1.0,
          pitch: options.pitch ?? 1.0,
        },
      })
        .then(audioUrl => {
          this.updateStatus('playing');

          const audio = new Audio(audioUrl);
          this.currentAudio = audio;

          audio.onended = () => {
            this.currentAudio = null;
            resolve();
          };

          audio.onerror = (error) => {
            console.error('音频播放错误:', error);
            this.currentAudio = null;
            reject(new Error('音频播放失败'));
          };

          audio.play().catch(reject);
        })
        .catch((error) => {
          console.error('TTS合成错误:', error);
          reject(error);
        });
    });
  }

  /**
   * 更新状态
   */
  private updateStatus(status: TTSStatus): void {
    this.status = status;
    this.callbacks.onStatusChange?.(status, this.currentMessageId || undefined);
  }

  /**
   * 处理错误
   */
  private handleError(error: string): void {
    console.error('TTS错误:', error);
    this.updateStatus('error');
    this.callbacks.onError?.(error, this.currentMessageId || undefined);
    // 错误后重置状态
    setTimeout(() => {
      if (this.status === 'error') {
        this.updateStatus('idle');
      }
    }, 3000);
  }

  /**
   * 销毁服务
   */
  destroy(): void {
    this.stop();
    this.callbacks = {};
  }
}

// 导出单例实例
export const ttsService = new TTSService();

// 导出类供需要多个实例时使用
export { TTSService };
