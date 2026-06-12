import { WebviewWindow } from '@tauri-apps/api/webviewWindow';
import { getCurrentWindow, PhysicalPosition } from '@tauri-apps/api/window';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';

/**
 * 窗口管理器
 * 负责创建和管理独立的 Tauri 窗口
 */
class WindowManager {
  private chatWindow: WebviewWindow | null = null;
  private chatReadyListener: (() => void) | null = null;
  private chatCloseListener: (() => void) | null = null;
  private toolbarWindow: WebviewWindow | null = null;
  private toolbarReadyListener: (() => void) | null = null;
  private initialized: boolean = false;
  private translateListenerUnlisten: (() => void) | null = null;
  private hideListenerUnlisten: (() => void) | null = null;
  private cancelListenerUnlisten: (() => void) | null = null;
  private isTranslating: boolean = false;
  private lastPrefillMessage: string = '';
  private lastPrefillTime: number = 0;
  private precreatedToolbar: WebviewWindow | null = null;
  private toolbarReady: boolean = false;

  /**
   * 初始化窗口管理器
   * 注册全局事件监听器，只应在应用启动时调用一次
   */
  async init(): Promise<void> {
    if (this.initialized) {
      console.log('[WindowManager] already initialized, skipping');
      return;
    }
    this.initialized = true;
    console.log('[WindowManager] initializing...');

    if (this.translateListenerUnlisten) {
      this.translateListenerUnlisten();
      this.translateListenerUnlisten = null;
    }

    this.translateListenerUnlisten = await listen<{ text: string; type: 'translate' | 'explain' }>('toolbar-action', async (event) => {
      const { text, type } = event.payload;
      console.log('[WindowManager] toolbar-action event received, text:', text, 'type:', type);
      if (this.isTranslating) {
        console.log('[WindowManager] 操作正在处理中，跳过重复触发');
        return;
      }
      this.isTranslating = true;
      try {
        await this.hideSelectionToolbar();
        const message = type === 'explain' ? `解释一下“${text}”` : `把"${text}"翻译为中文`;
        await this.openChatWithMessage(message);
      } finally {
        setTimeout(() => {
          this.isTranslating = false;
        }, 300);
      }
    });
    console.log('[WindowManager] toolbar-action listener registered');

    if (this.hideListenerUnlisten) {
      this.hideListenerUnlisten();
      this.hideListenerUnlisten = null;
    }

    this.hideListenerUnlisten = await listen('toolbar-hide', async () => {
      console.log('[WindowManager] toolbar-hide event received');
      await this.hideSelectionToolbar();
    });
    console.log('[WindowManager] toolbar-hide listener registered');

    // 监听取消选择事件（用户点击其他位置时隐藏工具栏）
    if (this.cancelListenerUnlisten) {
      this.cancelListenerUnlisten();
      this.cancelListenerUnlisten = null;
    }

    this.cancelListenerUnlisten = await listen('selection-cancel', async () => {
      console.log('[WindowManager] selection-cancel event received');
      await this.hideSelectionToolbar();
    });
    console.log('[WindowManager] selection-cancel listener registered');

    await this.precreateToolbarWindow();

    console.log('[WindowManager] initialization complete');
  }

  /**
   * 检查聊天窗口是否存在且可见
   */
  async isChatWindowOpen(): Promise<boolean> {
    try {
      const existingWindow = await WebviewWindow.getByLabel('chat');
      if (existingWindow) {
        const isVisible = await existingWindow.isVisible();
        if (isVisible) {
          this.chatWindow = existingWindow;
          return true;
        }
      }
    } catch {
      // 窗口不存在
    }
    return false;
  }

  /**
   * 获取聊天窗口实例
   */
  getChatWindow(): WebviewWindow | null {
    return this.chatWindow;
  }

  /**
   * 清理聊天窗口监听器
   */
  private cleanupChatListeners(): void {
    if (this.chatReadyListener) {
      this.chatReadyListener();
      this.chatReadyListener = null;
    }
    if (this.chatCloseListener) {
      this.chatCloseListener();
      this.chatCloseListener = null;
    }
  }

  /**
   * 清理工具栏监听器
   */
  private cleanupToolbarListeners(): void {
    if (this.toolbarReadyListener) {
      this.toolbarReadyListener();
      this.toolbarReadyListener = null;
    }
  }

  /**
   * 预创建工具栏窗口
   * 在应用启动时创建隐藏的工具栏窗口，提高第一次划词响应速度
   */
  private async precreateToolbarWindow(): Promise<void> {
    console.log('[WindowManager] precreateToolbarWindow called');

    if (this.precreatedToolbar) {
      console.log('[WindowManager] toolbar already precreated');
      return;
    }

    this.cleanupToolbarListeners();

    const unlistenReady = await listen('toolbar-page-ready', async () => {
      console.log('[WindowManager] toolbar-page-ready event received');
      this.toolbarReady = true;
    });
    this.toolbarReadyListener = unlistenReady;

    try {
      const mainWindow = getCurrentWindow();
      const mainPosition = await mainWindow.outerPosition();

      const toolbarWindow = new WebviewWindow('toolbar', {
        url: '/toolbar',
        title: '划词工具栏',
        width: 100,
        height: 33,
        resizable: false,
        transparent: true,
        decorations: false,
        alwaysOnTop: true,
        skipTaskbar: true,
        center: false,
        x: mainPosition.x,
        y: mainPosition.y,
        visible: false,
        focus: false,
      });

      this.precreatedToolbar = toolbarWindow;
      this.toolbarWindow = toolbarWindow;
      this.toolbarReady = false;

      toolbarWindow.onCloseRequested(async () => {
        this.cleanupToolbarListeners();
        try {
          await toolbarWindow.destroy();
        } catch {
          // 忽略销毁错误
        }
        this.precreatedToolbar = null;
        this.toolbarWindow = null;
        this.toolbarReady = false;
      });

      console.log('[WindowManager] toolbar window precreated successfully');
    } catch (error) {
      console.error('[WindowManager] Failed to precreate toolbar window:', error);
    }
  }

  /**
   * 销毁已存在的聊天窗口
   */
  private async destroyExistingChatWindow(): Promise<void> {
    this.cleanupChatListeners();

    try {
      const existingWindow = await WebviewWindow.getByLabel('chat');
      if (existingWindow) {
        try {
          await existingWindow.destroy();
        } catch {
          // 忽略销毁错误
        }
      }
    } catch {
      // 窗口不存在
    }
    this.chatWindow = null;
  }

  /**
   * 打开聊天窗口
   * 窗口初始不可见，等待页面通知"准备好"后再显示
   * @param prefillMessage - 可选的预填充消息，窗口准备好后自动发送
   */
  async openChatWindow(prefillMessage?: string): Promise<WebviewWindow | null> {
    // 检查窗口是否已存在且可见
    if (await this.isChatWindowOpen()) {
      try {
        const existingWindow = await WebviewWindow.getByLabel('chat');
        if (existingWindow) {
          await existingWindow.setFocus();
          this.cleanupChatListeners();
          return existingWindow;
        }
      } catch {
        // 继续创建新窗口
      }
    }

    // 销毁任何已存在的窗口（同时清理残留的监听器）
    await this.destroyExistingChatWindow();

    try {
      const mainWindow = getCurrentWindow();
      const mainPosition = await mainWindow.outerPosition();

      // 创建窗口，初始不可见
      const chatWindow = new WebviewWindow('chat', {
        url: '/chat',
        title: '消息栏',
        width: 360,
        height: 480,
        minWidth: 280,
        minHeight: 350,
        maxWidth: 600,
        maxHeight: 800,
        resizable: true,
        transparent: true,
        decorations: false,
        alwaysOnTop: true,
        skipTaskbar: false,
        center: false,
        x: mainPosition.x - 380,
        y: mainPosition.y,
        visible: false,
        focus: false,
      });

      this.chatWindow = chatWindow;

      // 监听页面"准备好"事件（一次性，触发后自动清理）
      const unlistenReady = await listen('chat-page-ready', async () => {
        console.log('[WindowManager] 📥 chat-page-ready 事件触发！');
        if (chatWindow) {
          try {
            await chatWindow.show();
            await chatWindow.setFocus();
            if (prefillMessage) {
              console.log('[WindowManager] 📤 发送 chat-prefill-message（路径B-chat-page-ready）, message:', prefillMessage);
              await chatWindow.emit('chat-prefill-message', {
                message: prefillMessage,
                autoSend: true,
              });
            }
          } catch (e) {
            console.error('[WindowManager] chat-page-ready 处理失败:', e);
          }
        }
        // 使命完成，立即清理自身防止重复触发
        if (this.chatReadyListener) {
          this.chatReadyListener();
          this.chatReadyListener = null;
          console.log('[WindowManager] ✅ chat-page-ready 监听器已自清理');
        }
      });
      this.chatReadyListener = unlistenReady;

      // 监听页面"关闭"事件（点击窗口关闭按钮触发）
      const unlistenClose = await listen('chat-page-close', async () => {
        await this.closeChatWindow();
      });
      this.chatCloseListener = unlistenClose;

      // 监听窗口关闭事件（系统关闭，如 Alt+F4）
      chatWindow.onCloseRequested(async () => {
        this.cleanupChatListeners();
        try {
          await chatWindow.destroy();
        } catch {
          // 忽略销毁错误
        }
        this.chatWindow = null;
      });

      return chatWindow;
    } catch (error) {
      console.error('Failed to create chat window:', error);
      return null;
    }
  }

  /**
   * 关闭聊天窗口
   */
  async closeChatWindow(): Promise<void> {
    this.cleanupChatListeners();

    try {
      const existingWindow = await WebviewWindow.getByLabel('chat');
      if (existingWindow) {
        // 先隐藏窗口，立即消除视觉效果
        try {
          await existingWindow.hide();
        } catch {
          // 忽略隐藏错误
        }
        // 然后销毁窗口
        try {
          await existingWindow.destroy();
        } catch {
          // 忽略销毁错误
        }
      }
    } catch {
      // 窗口不存在
    }
    this.chatWindow = null;
  }

  /**
   * 切换聊天窗口
   */
  async toggleChatWindow(): Promise<boolean> {
    const isOpen = await this.isChatWindowOpen();
    if (isOpen) {
      await this.closeChatWindow();
      return false;
    } else {
      await this.openChatWindow();
      return true;
    }
  }

  /**
   * 打开聊天窗口并发送预填充消息
   * 如果窗口已存在，直接聚焦并发送消息事件
   * 如果窗口不存在，创建窗口并在准备好后发送消息事件
   * @param message - 预填充的消息内容
   */
  async openChatWithMessage(message: string): Promise<WebviewWindow | null> {
    console.log('[WindowManager] openChatWithMessage called, message:', message);
    const now = Date.now();
    if (message === this.lastPrefillMessage && now - this.lastPrefillTime < 1000) {
      console.log('[WindowManager] ⛔ 跳过重复的预填充消息:', message);
      return this.chatWindow;
    }
    this.lastPrefillMessage = message;
    this.lastPrefillTime = now;
    console.log('[WindowManager] 去重检查通过，继续处理');

    // 检查窗口是否已存在且可见
    const chatOpen = await this.isChatWindowOpen();
    console.log('[WindowManager] isChatWindowOpen:', chatOpen);

    if (chatOpen) {
      try {
        const existingWindow = await WebviewWindow.getByLabel('chat');
        if (existingWindow) {
          console.log('[WindowManager] 📤 路径A：窗口已存在，直接发送 chat-prefill-message');
          await existingWindow.setFocus();
          await existingWindow.emit('chat-prefill-message', {
            message,
            autoSend: true,
          });
          console.log('[WindowManager] 📤 chat-prefill-message 已发送（路径A）');
          return existingWindow;
        }
      } catch {
        // 继续创建新窗口
      }
    }

    console.log('[WindowManager] 📤 路径B：窗口不存在，调用 openChatWindow');
    return this.openChatWindow(message);
  }

  /**
   * 显示划词工具栏
   * 优先使用预创建的窗口，提高响应速度
   * @param x - 鼠标 X 坐标
   * @param y - 鼠标 Y 坐标
   * @param text - 选中的文本
   */
  async showSelectionToolbar(x: number, y: number, text: string): Promise<WebviewWindow | null> {
    console.log('[WindowManager] showSelectionToolbar called, x:', x, 'y:', y, 'text:', text);

    // 优先使用预创建的窗口
    if (this.precreatedToolbar && this.toolbarReady) {
      console.log('[WindowManager] using precreated toolbar window');
      try {
        await this.precreatedToolbar.setPosition(new PhysicalPosition(x, y + 10));
        await this.precreatedToolbar.emit('toolbar-show', { text, x, y });
        await this.precreatedToolbar.show();
        return this.precreatedToolbar;
      } catch (error) {
        console.error('[WindowManager] Failed to use precreated toolbar:', error);
        this.precreatedToolbar = null;
        this.toolbarReady = false;
      }
    }

    // 检查工具栏窗口是否已存在
    let toolbarWindow: WebviewWindow | null = null;
    try {
      const existingWindow = await WebviewWindow.getByLabel('toolbar');
      if (existingWindow) {
        toolbarWindow = existingWindow;
        console.log('[WindowManager] existing toolbar window found');
      }
    } catch {
      // 窗口不存在
      console.log('[WindowManager] no existing toolbar window');
    }

    // 如果窗口不存在，创建新窗口
    if (!toolbarWindow) {
      console.log('[WindowManager] creating new toolbar window');
      this.cleanupToolbarListeners();

      // 用于存储新创建的窗口引用
      let newWindow: WebviewWindow | null = null;

      // 注册 toolbar-page-ready 监听器（每次创建窗口时需要）
      let isReady = false;
      const unlistenReady = await listen('toolbar-page-ready', async () => {
        isReady = true;
        if (newWindow) {
          try {
            await newWindow.setPosition(new PhysicalPosition(x, y + 10));
            await newWindow.emit('toolbar-show', { text, x, y });
            await newWindow.show();
          } catch (e) {
            console.error('发送工具栏数据失败:', e);
          }
        }
      });
      this.toolbarReadyListener = unlistenReady;

      try {
        newWindow = new WebviewWindow('toolbar', {
          url: '/toolbar',
          title: '划词工具栏',
          width: 100,
          height: 33,
          resizable: false,
          transparent: true,
          decorations: false,
          alwaysOnTop: true,
          skipTaskbar: true,
          center: false,
          x: x,
          y: y + 10,
          visible: false,
          focus: true,
        });

        toolbarWindow = newWindow;
        this.toolbarWindow = newWindow;

        // 等待页面准备好（带超时机制）
        await new Promise<void>((resolve) => {
          const checkReady = () => {
            if (isReady) {
              resolve();
            } else {
              setTimeout(checkReady, 50);
            }
          };
          checkReady();

          setTimeout(async () => {
            if (!isReady && newWindow) {
              try {
                await newWindow.setPosition(new PhysicalPosition(x, y + 10));
                await newWindow.emit('toolbar-show', { text, x, y });
                await newWindow.show();
              } catch {
                // 忽略错误
              }
            }
            resolve();
          }, 1000);
        });

        // 监听窗口关闭事件
        toolbarWindow.onCloseRequested(async () => {
          this.cleanupToolbarListeners();
          try {
            await toolbarWindow?.destroy();
          } catch {
            // 忽略销毁错误
          }
          this.toolbarWindow = null;
          this.precreatedToolbar = null;
          this.toolbarReady = false;
        });
      } catch (error) {
        console.error('Failed to create toolbar window:', error);
        return null;
      }
    } else {
      // 窗口已存在，更新位置和数据
      try {
        await toolbarWindow.setPosition(new PhysicalPosition(x, y + 10));
        await toolbarWindow.emit('toolbar-show', { text, x, y });
        await toolbarWindow.show();
      } catch {
        // 忽略错误
      }
    }

    return toolbarWindow;
  }

  /**
   * 隐藏划词工具栏
   * 只隐藏窗口不销毁，保留预创建窗口供下次使用
   */
  async hideSelectionToolbar(): Promise<void> {
    console.log('[WindowManager] hideSelectionToolbar called');

    // 清除后端工具栏可见状态
    try {
      await invoke('clear_toolbar_visible');
    } catch {
      // 忽略错误
    }

    try {
      const existingWindow = await WebviewWindow.getByLabel('toolbar');
      if (existingWindow) {
        console.log('[WindowManager] hiding toolbar window');
        await existingWindow.hide();
        console.log('[WindowManager] toolbar window hidden');
      }
    } catch {
      // 窗口不存在
    }
  }
}

// 导出单例
export const windowManager = new WindowManager();
