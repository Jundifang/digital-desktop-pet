import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';

/**
 * 划词事件数据
 */
export interface SelectionEventData {
  /** 选中的文本内容 */
  text: string;
  /** 鼠标 X 坐标 */
  x: number;
  /** 鼠标 Y 坐标 */
  y: number;
}

/**
 * 应用模式类型
 */
export type AppMode = 'study' | 'slacking';

/**
 * 划词服务接口
 */
export interface SelectionService {
  /** 启动划词监听 */
  start(): Promise<void>;
  /** 停止划词监听 */
  stop(): Promise<void>;
  /** 检查钩子是否运行中 */
  isRunning(): Promise<boolean>;
  /** 注册划词回调，返回取消订阅函数 */
  onSelection(callback: (data: SelectionEventData) => void): () => void;
  /** 设置当前模式 */
  setMode(mode: AppMode): void;
}

/**
 * 划词服务类
 * 封装 Tauri 划词钩子的启动、停止和事件监听
 */
class SelectionServiceImpl implements SelectionService {
  /** 当前应用模式 */
  private mode: AppMode = 'study';
  /** 事件监听器取消函数 */
  private unlisten: UnlistenFn | null = null;
  /** 回调函数列表 */
  private callbacks: Set<(data: SelectionEventData) => void> = new Set();
  /** 钩子运行状态 */
  private running: boolean = false;
  /** 是否正在启动 */
  private isStarting: boolean = false;
  /** 是否正在停止 */
  private isStopping: boolean = false;
  /** 是否已注册事件监听器 */
  private listenerRegistered: boolean = false;

  /**
   * 启动划词监听
   * 调用后端命令启动鼠标钩子，并注册事件监听
   */
  async start(): Promise<void> {
    if (this.running || this.isStarting) {
      return;
    }

    this.isStarting = true;
    try {
      await invoke('start_selection_hook');
      this.running = true;
      await this.setupEventListener();
    } catch (error) {
      console.error('启动划词钩子失败:', error);
      throw error;
    } finally {
      this.isStarting = false;
    }
  }

  /**
   * 停止划词监听
   * 调用后端命令停止鼠标钩子，并移除事件监听
   */
  async stop(): Promise<void> {
    if (!this.running || this.isStopping) {
      return;
    }

    this.isStopping = true;
    try {
      await invoke('stop_selection_hook');
      this.running = false;
      this.removeEventListener();
    } catch (error) {
      console.error('停止划词钩子失败:', error);
      throw error;
    } finally {
      this.isStopping = false;
    }
  }

  /**
   * 检查钩子是否运行中
   * @returns 钩子运行状态
   */
  async isRunning(): Promise<boolean> {
    try {
      const result = await invoke<boolean>('is_selection_hook_running');
      this.running = result;
      return result;
    } catch (error) {
      console.error('检查钩子状态失败:', error);
      return false;
    }
  }

  /**
   * 注册划词回调函数
   * @param callback 划词事件回调
   * @returns 取消订阅函数
   */
  onSelection(callback: (data: SelectionEventData) => void): () => void {
    this.callbacks.add(callback);
    return () => {
      this.callbacks.delete(callback);
    };
  }

  /**
   * 设置当前模式
   * @param mode 应用模式（study: 学习模式, slacking: 摸鱼模式）
   */
  setMode(mode: AppMode): void {
    this.mode = mode;
  }

  /**
   * 获取当前模式
   * @returns 当前应用模式
   */
  getMode(): AppMode {
    return this.mode;
  }

  /**
   * 设置事件监听器
   * 防止重复注册（React StrictMode 会导致 useEffect 执行两次）
   */
  private async setupEventListener(): Promise<void> {
    if (this.listenerRegistered) {
      return;
    }

    this.listenerRegistered = true;
    this.unlisten = await listen<SelectionEventData>('selection-text-captured', (event) => {
      if (this.mode === 'study') {
        this.notifyCallbacks(event.payload);
      }
    });
  }

  /**
   * 移除事件监听器
   */
  private removeEventListener(): void {
    if (this.unlisten) {
      this.unlisten();
      this.unlisten = null;
    }
    this.listenerRegistered = false;
  }

  /**
   * 通知所有回调函数
   * @param data 划词事件数据
   */
  private notifyCallbacks(data: SelectionEventData): void {
    this.callbacks.forEach((callback) => {
      try {
        callback(data);
      } catch (error) {
        console.error('划词回调执行错误:', error);
      }
    });
  }

  /**
   * 销毁服务
   * 停止钩子并清理所有资源
   */
  async destroy(): Promise<void> {
    await this.stop();
    this.callbacks.clear();
  }
}

export const selectionService: SelectionService = new SelectionServiceImpl();
