import { invoke } from '@tauri-apps/api/core';
import { listen, Event } from '@tauri-apps/api/event';

/**
 * 消息角色类型
 */
export type MessageRole = 'user' | 'assistant' | 'system';

/**
 * 聊天消息接口
 */
export interface ChatMessage {
  id: string;
  role: MessageRole;
  content: string;
  reasoning?: string;
  reasoningDuration?: number;
  timestamp: Date;
  isStreaming?: boolean;
  error?: string;
}

/**
 * 流式响应数据接口
 */
export interface StreamChunk {
  id: string;
  content?: string;
  reasoning?: string;
  reasoningDuration?: number;
  done?: boolean;
  error?: string;
}

/**
 * 聊天请求配置
 */
export interface ChatRequestConfig {
  model?: string;
  temperature?: number;
  maxTokens?: number;
  stream?: boolean;
}

/**
 * 超时配置
 */
const TIMEOUT_CONFIG = {
  /** 初始连接超时（等待第一个响应） */
  INITIAL_TIMEOUT: 120000,
  /** 流式响应超时（两个chunk之间的最大间隔） */
  CHUNK_TIMEOUT: 60000,
  /** 是否启用调试日志 */
  DEBUG: true,
};

/**
 * 生成唯一ID
 */
export function generateMessageId(): string {
  return `${Date.now()}-${Math.random().toString(36).substring(2, 9)}`;
}

/**
 * 聊天服务类
 * 处理与LLM的通信，支持流式响应
 * 
 * 设计参考 open-webui 的流式响应处理机制：
 * - 使用事件监听器接收流式数据
 * - 实现超时重置机制，避免闲置时误报超时
 * - 支持请求取消和资源清理
 */
class ChatService {
  private abortController: AbortController | null = null;
  private unsubscribeFn: (() => void) | null = null;
  private timeoutId: ReturnType<typeof setTimeout> | null = null;
  private chunkTimeoutId: ReturnType<typeof setTimeout> | null = null;
  private isRequestActive: boolean = false;
  private currentMessageId: string | null = null;

  /**
   * 清除所有超时计时器
   */
  private clearAllTimeouts(): void {
    if (this.timeoutId) {
      clearTimeout(this.timeoutId);
      this.timeoutId = null;
    }
    if (this.chunkTimeoutId) {
      clearTimeout(this.chunkTimeoutId);
      this.chunkTimeoutId = null;
    }
  }

  /**
   * 重置chunk超时计时器
   * 每次收到数据时调用，防止闲置时误报超时
   */
  private resetChunkTimeout(
    onTimeout: () => void,
    timeout: number = TIMEOUT_CONFIG.CHUNK_TIMEOUT
  ): void {
    if (this.chunkTimeoutId) {
      clearTimeout(this.chunkTimeoutId);
    }
    this.chunkTimeoutId = setTimeout(() => {
      if (TIMEOUT_CONFIG.DEBUG) {
        console.log('[ChatService] Chunk timeout triggered');
      }
      onTimeout();
    }, timeout);
  }

  /**
   * 发送消息并获取流式响应
   * 
   * 超时机制说明：
   * 1. 初始超时：等待第一个响应，默认120秒（Ollama冷启动可能需要较长时间）
   * 2. Chunk超时：两个chunk之间的最大间隔，默认60秒
   * 3. 每收到一个chunk，重置chunk超时计时器
   * 
   * @param messages 历史消息列表
   * @param onChunk 流式数据回调
   * @param config 请求配置
   * @returns Promise<void>
   */
  async sendMessageStream(
    messages: Array<{ role: MessageRole; content: string }>,
    onChunk: (chunk: StreamChunk) => void,
    config: ChatRequestConfig = {}
  ): Promise<void> {
    // 取消之前的请求
    this.abortController?.abort();
    this.abortController = new AbortController();

    const { signal } = this.abortController;
    const messageId = generateMessageId();

    // 设置请求状态
    this.isRequestActive = true;
    this.currentMessageId = messageId;

    try {
      // 先清理之前的监听器和超时
      await this.cleanup();

      // 标记是否已收到第一个响应
      let hasReceivedFirstChunk = false;

      // 设置初始超时（在 invoke 之前设置，确保正确计时）
      // Ollama 闲置后可能需要重新加载模型，设置较长超时
      this.timeoutId = setTimeout(() => {
        if (TIMEOUT_CONFIG.DEBUG) {
          console.log('[ChatService] Initial timeout triggered');
        }
        // 校验请求状态和 messageId
        if (!this.isRequestActive || this.currentMessageId !== messageId) {
          if (TIMEOUT_CONFIG.DEBUG) {
            console.log('[ChatService] Timeout ignored: request already completed or messageId mismatch');
          }
          return;
        }
        onChunk({
          id: messageId,
          error: '连接超时，请检查Ollama服务是否运行',
          done: true,
        });
        this.abort();
      }, TIMEOUT_CONFIG.INITIAL_TIMEOUT);

      // 监听流式响应事件
      this.unsubscribeFn = await listen('chat-stream-chunk', (event: Event<StreamChunk>) => {
        if (signal.aborted) return;
        
        const chunk = event.payload;

        // 调试日志：显示收到的所有chunk
        if (TIMEOUT_CONFIG.DEBUG) {
          console.log('[ChatService] 收到 chunk:', {
            content: chunk.content?.substring(0, 50),
            reasoning: chunk.reasoning?.substring(0, 50),
            reasoningDuration: chunk.reasoningDuration,
            done: chunk.done,
            error: chunk.error,
          });
        }

        // 收到第一个chunk后，切换到chunk超时模式
        if (!hasReceivedFirstChunk && (chunk.content || chunk.reasoning || chunk.done)) {
          hasReceivedFirstChunk = true;
          // 清除初始超时，启用chunk超时
          if (this.timeoutId) {
            clearTimeout(this.timeoutId);
            this.timeoutId = null;
          }
          if (TIMEOUT_CONFIG.DEBUG) {
            console.log('[ChatService] First chunk received, switched to chunk timeout mode');
          }
        }

        // 每次收到数据，重置chunk超时
        if (hasReceivedFirstChunk && !chunk.done && !chunk.error) {
          this.resetChunkTimeout(() => {
            // 校验请求状态和 messageId
            if (!this.isRequestActive || this.currentMessageId !== messageId) {
              if (TIMEOUT_CONFIG.DEBUG) {
                console.log('[ChatService] Chunk timeout ignored: request already completed or messageId mismatch');
              }
              return;
            }
            onChunk({
              id: messageId,
              error: '响应超时，请稍后重试',
              done: true,
            });
            this.abort();
          });
        }

        onChunk({ ...chunk, id: messageId });

        if (chunk.done || chunk.error) {
          this.isRequestActive = false;
          this.currentMessageId = null;
          this.clearAllTimeouts();
          this.cleanup();
        }
      });

      // 调用Tauri后端API发起聊天请求
      await invoke('send_chat_message', {
        messages: messages.map(m => ({
          role: m.role,
          content: m.content,
        })),
        config: {
          model: config.model || 'default',
          temperature: config.temperature ?? 0.7,
          max_tokens: config.maxTokens ?? 8192,
          stream: true,
        },
      });

    } catch (error) {
      this.isRequestActive = false;
      this.currentMessageId = null;
      this.clearAllTimeouts();
      await this.cleanup();
      
      const errorMessage = error instanceof Error ? error.message : '发送消息失败';
      console.error('[ChatService] 发送消息失败:', error);
      
      onChunk({
        id: messageId,
        error: errorMessage,
        done: true,
      });
    }
  }

  /**
   * 取消当前请求
   */
  abort(): void {
    this.isRequestActive = false;
    this.currentMessageId = null;
    this.abortController?.abort();
    this.clearAllTimeouts();
    this.cleanup();
  }

  /**
   * 销毁服务实例（用于组件卸载时清理）
   */
  destroy(): void {
    this.abort();
  }

  /**
   * 清理资源
   */
  private async cleanup(): Promise<void> {
    if (this.unsubscribeFn) {
      this.unsubscribeFn();
      this.unsubscribeFn = null;
    }
  }
}

// 导出单例实例
export const chatService = new ChatService();
