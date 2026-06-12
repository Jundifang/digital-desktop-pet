import { useState, useCallback, useRef, useEffect } from 'react';
import './MainWindow.css';
import Live2DEntrance from '../../services/live2d/entrance';
import SettingsModal from '../SettingsModal/SettingsModal';
import { windowManager } from '../../services/windowManager';
import { selectionService, SelectionEventData } from '../../services/selectionService';

type ModeType = 'study' | 'slacking';

/**
 * 主窗口组件
 * M窗口：垂直布局，M2模型展示区(6/7) + M1功能按钮区(1/7)
 */
export default function MainWindow() {
  // 聊天窗口显示状态（用于按钮状态显示）
  const [isChatOpen, setIsChatOpen] = useState(false);
  // 当前模式
  const [mode, setMode] = useState<ModeType>('study');
  // 设置窗口显示状态
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  // 主窗口引用
  const mainWindowRef = useRef<HTMLDivElement>(null);
  // 防止 StrictMode 导致重复初始化 windowManager
  const isWindowManagerInitializedRef = useRef(false);
  // 防止 StrictMode 导致重复初始化 selectionService
  const isSelectionServiceInitializedRef = useRef(false);

  // 检查聊天窗口状态
  useEffect(() => {
    const checkChatWindow = async () => {
      const isOpen = await windowManager.isChatWindowOpen();
      setIsChatOpen(isOpen);
    };
    
    checkChatWindow();
    const interval = setInterval(checkChatWindow, 500);
    return () => clearInterval(interval);
  }, []);

  /**
   * 初始化窗口管理器
   * 注册全局事件监听器，只执行一次
   * 使用 ref 防止 React StrictMode 导致重复初始化
   */
  useEffect(() => {
    if (isWindowManagerInitializedRef.current) {
      return;
    }
    isWindowManagerInitializedRef.current = true;
    windowManager.init();
  }, []);

  /**
   * 启动划词服务并注册回调
   * 收到选中文本事件后，显示独立工具栏窗口
   * 使用 ref 防止 React StrictMode 导致重复初始化
   */
  useEffect(() => {
    console.log('[MainWindow] useEffect for selectionService, ref:', isSelectionServiceInitializedRef.current);
    if (isSelectionServiceInitializedRef.current) {
      console.log('[MainWindow] skipping - already initialized');
      return;
    }
    isSelectionServiceInitializedRef.current = true;
    console.log('[MainWindow] initializing selectionService...');

    let unsubscribe: (() => void) | null = null;

    const initSelectionService = async () => {
      try {
        await selectionService.start();
        console.log('[MainWindow] selectionService started, registering callback');
        unsubscribe = selectionService.onSelection((data: SelectionEventData) => {
          console.log('[MainWindow] onSelection callback triggered, text:', data.text);
          windowManager.showSelectionToolbar(data.x, data.y, data.text);
        });
        console.log('[MainWindow] callback registered');
      } catch (error) {
        console.error('启动划词服务失败:', error);
      }
    };

    initSelectionService();

    return () => {
      console.log('[MainWindow] cleanup - stopping selectionService');
      if (unsubscribe) {
        unsubscribe();
      }
      selectionService.stop();
    };
  }, []);

  /**
   * 模式变化时同步到 selectionService
   */
  useEffect(() => {
    selectionService.setMode(mode);
  }, [mode]);

  /**
   * 切换聊天窗口显示状态
   */
  const toggleChat = useCallback(async () => {
    const newState = await windowManager.toggleChatWindow();
    setIsChatOpen(newState);
  }, []);

  /**
   * 切换模式
   * 切换到摸鱼模式时，关闭当前显示的工具栏
   */
  const toggleMode = useCallback(async () => {
    setMode(prev => {
      const newMode = prev === 'study' ? 'slacking' : 'study';
      if (newMode === 'slacking') {
        windowManager.hideSelectionToolbar();
      }
      return newMode;
    });
  }, []);

  /**
   * 打开设置窗口
   */
  const openSettings = useCallback(() => {
    setIsSettingsOpen(true);
  }, []);

  /**
   * 关闭设置窗口
   */
  const closeSettings = useCallback(() => {
    setIsSettingsOpen(false);
  }, []);

  /**
   * 处理 M1 区域的鼠标移动事件
   */
  const handleMouseMove = useCallback((e: React.MouseEvent) => {
    const subdelegate = (window as any).__live2d_subdelegate__;
    if (subdelegate) {
      subdelegate.onPointMoved(e.pageX, e.pageY);
    }
  }, []);

  /**
   * 处理 M1 区域的鼠标进入事件
   */
  const handleMouseEnter = useCallback((e: React.MouseEvent) => {
    const subdelegate = (window as any).__live2d_subdelegate__;
    if (subdelegate) {
      subdelegate.onPointMoved(e.pageX, e.pageY);
    }
  }, []);

  /**
   * 处理 M1 区域的鼠标离开事件
   */
  const handleMouseLeave = useCallback(() => {
    // 不做任何处理，让 M2 的 canvas 事件自然接管
  }, []);

  return (
    <div className="main-window" ref={mainWindowRef}>
      {/* M2: 模型展示区 - 6/7 */}
      <div className="model-area">
        <Live2DEntrance />
      </div>

      {/* M1: 功能按钮区 - 1/7 */}
      <div
        className="button-area"
        onMouseMove={handleMouseMove}
        onMouseEnter={handleMouseEnter}
        onMouseLeave={handleMouseLeave}
      >
        {/* 聊天按钮 */}
        <button
          className={`control-btn ${isChatOpen ? 'active' : ''}`}
          data-tooltip={isChatOpen ? '关闭聊天' : '聊天'}
          onClick={toggleChat}
          aria-label={isChatOpen ? '关闭聊天窗口' : '打开聊天窗口'}
        >
          <span className="btn-icon">💬</span>
          <span className="btn-text">聊天</span>
        </button>

        {/* 模式切换按钮 */}
        <button
          className={`control-btn mode-btn ${mode === 'study' ? 'study-mode' : 'slacking-mode'}`}
          data-tooltip={mode === 'study' ? '切换至摸鱼模式' : '切换至学习模式'}
          onClick={toggleMode}
          aria-label={`当前模式：${mode === 'study' ? '学习' : '摸鱼'}`}
        >
          <span className="btn-icon">{mode === 'study' ? '📚' : '🎮'}</span>
          <span className="btn-text">{mode === 'study' ? '学习模式' : '摸鱼模式'}</span>
        </button>

        {/* 设置按钮 */}
        <button
          className="control-btn"
          data-tooltip="设置"
          onClick={openSettings}
          aria-label="打开设置"
        >
          <span className="btn-icon">⚙️</span>
          <span className="btn-text">设置</span>
        </button>
      </div>

      {/* 设置窗口 - 模态窗口 */}
      <SettingsModal isOpen={isSettingsOpen} onClose={closeSettings} />
    </div>
  );
}
