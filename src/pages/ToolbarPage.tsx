import { useEffect, useState, useCallback, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
// import { getCurrentWindow } from '@tauri-apps/api/window';
import './ToolbarPage.css';

interface ToolbarData {
  text: string;
  x: number;
  y: number;
}

/**
 * 工具栏页面
 * 作为独立的 Tauri 窗口运行
 * 显示翻译按钮，支持拖动
 */
export default function ToolbarPage() {
  const [selectedText, setSelectedText] = useState('');
  const toolbarRef = useRef<HTMLDivElement>(null);
  const hasNotifiedRef = useRef(false);

  /**
   * 页面加载完成后通知窗口管理器
   */
  useEffect(() => {
    if (hasNotifiedRef.current) return;
    hasNotifiedRef.current = true;

    import('@tauri-apps/api/event').then(({ emit }) => {
      requestAnimationFrame(() => {
        emit('toolbar-page-ready');
      });
    });
  }, []);

  /**
   * 监听工具栏显示事件
   */
  useEffect(() => {
    let unlisten: (() => void) | null = null;

    const setupListener = async () => {
      unlisten = await listen<ToolbarData>('toolbar-show', async (event) => {
        setSelectedText(event.payload.text);
      });
    };

    setupListener();

    return () => {
      if (unlisten) {
        unlisten();
      }
    };
  }, []);

  /**
   * 处理工具栏按钮点击
   * @param type - 操作类型：'translate' 翻译 | 'explain' 解释
   */
  const handleAction = useCallback(async (type: 'translate' | 'explain') => {
    if (!selectedText.trim()) return;

    console.log(`[ToolbarPage] handleAction called, type: ${type}, text:`, selectedText);
    const { emit } = await import('@tauri-apps/api/event');
    emit('toolbar-action', { text: selectedText, type });
  }, [selectedText]);

  /**
   * 处理关闭按钮点击
   * 发送事件通知 windowManager 隐藏工具栏
   */
  const handleClose = useCallback(async () => {
    console.log('[ToolbarPage] handleClose called');
    const { emit } = await import('@tauri-apps/api/event');
    emit('toolbar-hide');
  }, []);

  /**
   * 点击空白区域隐藏
   * 发送事件通知 windowManager 隐藏工具栏
   */
  useEffect(() => {
    const handleClickOutside = async (e: MouseEvent) => {
      if (toolbarRef.current && !toolbarRef.current.contains(e.target as Node)) {
        console.log('[ToolbarPage] handleClickOutside called');
        const { emit } = await import('@tauri-apps/api/event');
        emit('toolbar-hide');
      }
    };

    const handleEscape = async (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        console.log('[ToolbarPage] handleEscape called');
        const { emit } = await import('@tauri-apps/api/event');
        emit('toolbar-hide');
      }
    };

    document.addEventListener('click', handleClickOutside);
    document.addEventListener('keydown', handleEscape);

    return () => {
      document.removeEventListener('click', handleClickOutside);
      document.removeEventListener('keydown', handleEscape);
    };
  }, []);

  return (
    <div className="toolbar-page">
      <div
        ref={toolbarRef}
        className="selection-toolbar"
        data-tauri-drag-region
      >
        <div className="toolbar-drag-handle" data-tauri-drag-region>
          <div className="drag-dots">
            <span className="dot" />
            <span className="dot" />
            <span className="dot" />
            <span className="dot" />
            <span className="dot" />
            <span className="dot" />
          </div>
        </div>
        <button
          className="toolbar-translate-btn"
          onClick={() => handleAction('translate')}
          disabled={!selectedText.trim()}
        >
          翻译
        </button>
        <button
          className="toolbar-translate-btn"
          onClick={() => handleAction('explain')}
          disabled={!selectedText.trim()}
        >
          解释
        </button>
        <button
          className="toolbar-close-btn"
          onClick={handleClose}
          title="关闭"
        >
          ×
        </button>
      </div>
    </div>
  );
}
