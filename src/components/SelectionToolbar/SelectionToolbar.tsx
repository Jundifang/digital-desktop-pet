import { useState, useRef, useEffect, useCallback } from 'react';
import './SelectionToolbar.css';

interface SelectionToolbarProps {
  visible: boolean;
  position: { x: number; y: number };
  selectedText: string;
  onTranslate: (text: string) => void;
  onHide: () => void;
}

export function SelectionToolbar({
  visible,
  position,
  selectedText,
  onTranslate,
  onHide,
}: SelectionToolbarProps) {
  const [adjustedPosition, setAdjustedPosition] = useState({ x: 0, y: 0 });
  const [isDragging, setIsDragging] = useState(false);
  const [dragOffset, setDragOffset] = useState({ x: 0, y: 0 });
  const toolbarRef = useRef<HTMLDivElement>(null);

  /**
   * 计算工具栏位置，避免超出视口边界
   */
  const calculatePosition = useCallback((x: number, y: number) => {
    if (!toolbarRef.current) return { x, y };

    const rect = toolbarRef.current.getBoundingClientRect();
    const toolbarWidth = rect.width || 120;
    const toolbarHeight = rect.height || 40;
    const padding = 10;

    let adjustedX = x;
    let adjustedY = y;

    if (x + toolbarWidth + padding > window.innerWidth) {
      adjustedX = window.innerWidth - toolbarWidth - padding;
    }
    if (x < padding) {
      adjustedX = padding;
    }
    if (y + toolbarHeight + padding > window.innerHeight) {
      adjustedY = window.innerHeight - toolbarHeight - padding;
    }
    if (y < padding) {
      adjustedY = padding;
    }

    return { x: adjustedX, y: adjustedY };
  }, []);

  /**
   * 更新工具栏位置
   */
  useEffect(() => {
    if (visible && toolbarRef.current) {
      const newPosition = calculatePosition(position.x, position.y);
      setAdjustedPosition(newPosition);
    }
  }, [visible, position, calculatePosition]);

  /**
   * 处理拖动开始
   */
  const handleDragStart = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setIsDragging(true);
    setDragOffset({
      x: e.clientX - adjustedPosition.x,
      y: e.clientY - adjustedPosition.y,
    });
  }, [adjustedPosition]);

  /**
   * 处理拖动移动
   */
  useEffect(() => {
    if (!isDragging) return;

    const handleMouseMove = (e: MouseEvent) => {
      const newX = e.clientX - dragOffset.x;
      const newY = e.clientY - dragOffset.y;
      const newPosition = calculatePosition(newX, newY);
      setAdjustedPosition(newPosition);
    };

    const handleMouseUp = () => {
      setIsDragging(false);
    };

    document.addEventListener('mousemove', handleMouseMove);
    document.addEventListener('mouseup', handleMouseUp);

    return () => {
      document.removeEventListener('mousemove', handleMouseMove);
      document.removeEventListener('mouseup', handleMouseUp);
    };
  }, [isDragging, dragOffset, calculatePosition]);

  /**
   * 点击空白区域隐藏工具栏
   */
  useEffect(() => {
    if (!visible) return;

    const handleClickOutside = (e: MouseEvent) => {
      if (toolbarRef.current && !toolbarRef.current.contains(e.target as Node)) {
        onHide();
      }
    };

    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onHide();
      }
    };

    document.addEventListener('mousedown', handleClickOutside);
    document.addEventListener('keydown', handleEscape);

    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('keydown', handleEscape);
    };
  }, [visible, onHide]);

  /**
   * 处理翻译按钮点击
   */
  const handleTranslate = useCallback(() => {
    if (selectedText.trim()) {
      onTranslate(selectedText);
      onHide();
    }
  }, [selectedText, onTranslate, onHide]);

  if (!visible) return null;

  return (
    <div
      ref={toolbarRef}
      className={`selection-toolbar ${isDragging ? 'dragging' : ''}`}
      style={{
        left: `${adjustedPosition.x}px`,
        top: `${adjustedPosition.y}px`,
      }}
    >
      <div
        className="toolbar-drag-handle"
        onMouseDown={handleDragStart}
        title="拖动移动"
      >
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
        onClick={handleTranslate}
        disabled={!selectedText.trim()}
      >
        翻译
      </button>
    </div>
  );
}
