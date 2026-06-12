/**
 * 对话历史服务
 * 管理对话的保存、加载和删除
 */

import type { ChatMessage } from './chatService';

/**
 * 对话数据结构
 */
export interface ChatHistory {
  id: string;
  title: string;
  messages: ChatMessage[];
  createdAt: Date;
  updatedAt: Date;
}

/**
 * 对话历史服务类
 */
class ChatHistoryService {
  private readonly STORAGE_KEY = 'desktop-pet-chat-history';
  private histories: Map<string, ChatHistory> = new Map();

  /**
   * 初始化服务，从localStorage加载对话历史
   */
  constructor() {
    this.loadFromStorage();
  }

  /**
   * 从localStorage加载对话历史
   */
  private loadFromStorage(): void {
    try {
      const data = localStorage.getItem(this.STORAGE_KEY);
      if (data) {
        const parsed = JSON.parse(data);
        const entries: [string, ChatHistory][] = Object.entries(parsed).map(([id, history]: [string, any]) => [
          id,
          {
            id,
            title: history.title,
            messages: history.messages.map((msg: any) => ({
              ...msg,
              timestamp: new Date(msg.timestamp),
            })),
            createdAt: new Date(history.createdAt),
            updatedAt: new Date(history.updatedAt),
          }
        ]);
        this.histories = new Map(entries);
      }
    } catch (error) {
      console.error('Failed to load chat history:', error);
      this.histories = new Map();
    }
  }

  /**
   * 保存对话历史到localStorage
   */
  private saveToStorage(): void {
    try {
      const data = Object.fromEntries(
        Array.from(this.histories.entries()).map(([id, history]) => [
          id,
          {
            ...history,
            createdAt: history.createdAt.toISOString(),
            updatedAt: history.updatedAt.toISOString(),
          },
        ])
      );
      localStorage.setItem(this.STORAGE_KEY, JSON.stringify(data));
    } catch (error) {
      console.error('Failed to save chat history:', error);
    }
  }

  /**
   * 获取所有对话历史
   * @returns 对话历史列表，按更新时间降序排列
   */
  getAllHistories(): ChatHistory[] {
    return Array.from(this.histories.values()).sort(
      (a, b) => b.updatedAt.getTime() - a.updatedAt.getTime()
    );
  }

  /**
   * 根据ID获取对话历史
   * @param id 对话ID
   * @returns 对话历史，如果不存在则返回null
   */
  getHistoryById(id: string): ChatHistory | null {
    return this.histories.get(id) || null;
  }

  /**
   * 保存对话历史
   * @param history 对话历史
   */
  saveHistory(history: ChatHistory): void {
    this.histories.set(history.id, {
      ...history,
      updatedAt: new Date(),
    });
    this.saveToStorage();
  }

  /**
   * 创建新对话
   * @param title 对话标题
   * @returns 新创建的对话
   */
  createHistory(title: string = '新对话'): ChatHistory {
    const history: ChatHistory = {
      id: `chat-${Date.now()}-${Math.random().toString(36).substring(2, 9)}`,
      title,
      messages: [],
      createdAt: new Date(),
      updatedAt: new Date(),
    };
    this.saveHistory(history);
    return history;
  }

  /**
   * 更新对话消息
   * @param id 对话ID
   * @param messages 消息列表
   */
  updateMessages(id: string, messages: ChatMessage[]): void {
    const history = this.histories.get(id);
    if (history) {
      history.messages = messages;
      history.updatedAt = new Date();
      this.saveToStorage();
    }
  }

  /**
   * 更新对话标题
   * @param id 对话ID
   * @param title 新标题
   */
  updateTitle(id: string, title: string): void {
    const history = this.histories.get(id);
    if (history) {
      history.title = title;
      history.updatedAt = new Date();
      this.saveToStorage();
    }
  }

  /**
   * 删除对话历史
   * @param id 对话ID
   */
  deleteHistory(id: string): void {
    this.histories.delete(id);
    this.saveToStorage();
  }

  /**
   * 清空所有对话历史
   */
  clearAllHistories(): void {
    this.histories.clear();
    this.saveToStorage();
  }

  /**
   * 生成对话标题（基于第一条用户消息）
   * @param messages 消息列表
   * @returns 生成的标题
   */
  generateTitle(messages: ChatMessage[]): string {
    const firstUserMessage = messages.find(msg => msg.role === 'user');
    if (firstUserMessage && firstUserMessage.content) {
      const content = firstUserMessage.content.trim();
      return content.length > 20 ? content.substring(0, 20) + '...' : content;
    }
    return '新对话';
  }
}

/**
 * 导出单例实例
 */
export const chatHistoryService = new ChatHistoryService();
