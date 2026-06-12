import { useEffect, useState, useRef } from 'react';
import './Thinking.css';

interface ThinkingProps {
  thinking: string;
  startTime?: Date;
  endTime?: Date;
}

/**
 * 思考过程显示组件
 * 显示模型的深度思考过程，支持折叠/展开
 */
export function Thinking({ thinking, startTime, endTime }: ThinkingProps) {
  const [isCollapsed, setIsCollapsed] = useState(true);
  const [hasUserInteracted, setHasUserInteracted] = useState(false);
  const [contentHeight, setContentHeight] = useState<number>(0);
  const [hasOverflow, setHasOverflow] = useState(false);
  const contentRef = useRef<HTMLDivElement>(null);
  const wrapperRef = useRef<HTMLDivElement>(null);

  const activelyThinking = startTime && !endTime;
  const finishedThinking = startTime && endTime;

  /**
   * 思考完成后自动折叠（仅当用户未手动交互时）
   */
  useEffect(() => {
    if (endTime && !hasUserInteracted) {
      setIsCollapsed(true);
    }
  }, [endTime, hasUserInteracted]);

  /**
   * 新的思考会话开始时重置用户交互标志
   */
  useEffect(() => {
    if (activelyThinking) {
      setHasUserInteracted(false);
    }
  }, [activelyThinking]);

  /**
   * 测量内容高度以实现动画
   */
  useEffect(() => {
    if (contentRef.current) {
      const resizeObserver = new ResizeObserver(() => {
        if (contentRef.current) {
          setContentHeight(contentRef.current.scrollHeight);
        }
      });
      resizeObserver.observe(contentRef.current);
      return () => resizeObserver.disconnect();
    }
  }, [thinking]);

  /**
   * 展开且正在思考时滚动到底部
   */
  useEffect(() => {
    if (activelyThinking && wrapperRef.current && !isCollapsed) {
      wrapperRef.current.scrollTop = wrapperRef.current.scrollHeight;
    }
  }, [thinking, activelyThinking, isCollapsed]);

  /**
   * 切换折叠状态
   */
  const handleToggle = () => {
    setIsCollapsed(!isCollapsed);
    setHasUserInteracted(true);
  };

  /**
   * 计算思考时间
   */
  const getThinkingTimeText = () => {
    if (!startTime || !endTime) return 'Thinking...';
    const thinkingTime = (endTime.getTime() - startTime.getTime()) / 1000;
    return `Thought for ${thinkingTime.toFixed(1)} seconds`;
  };

  return (
    <div className="think-container">
      <div
        className={`think-header ${isCollapsed ? 'collapsed' : 'expanded'}`}
        onClick={handleToggle}
      >
        {/* 灯泡图标 */}
        <svg
          className="think-bulb"
          viewBox="0 0 14 24"
          fill="none"
        >
          <path d="M0 6.01562C0 9.76562 2.24609 10.6934 2.87109 17.207C2.91016 17.5586 3.10547 17.7832 3.47656 17.7832H9.58984C9.9707 17.7832 10.166 17.5586 10.2051 17.207C10.8301 10.6934 13.0664 9.76562 13.0664 6.01562C13.0664 2.64648 10.1855 0 6.5332 0C2.88086 0 0 2.64648 0 6.01562ZM1.47461 6.01562C1.47461 3.37891 3.78906 1.47461 6.5332 1.47461C9.27734 1.47461 11.5918 3.37891 11.5918 6.01562C11.5918 8.81836 9.73633 9.48242 8.85742 16.3086H4.21875C3.33008 9.48242 1.47461 8.81836 1.47461 6.01562ZM3.44727 19.8926H9.62891C9.95117 19.8926 10.1953 19.6387 10.1953 19.3164C10.1953 19.0039 9.95117 18.75 9.62891 18.75H3.44727C3.125 18.75 2.87109 19.0039 2.87109 19.3164C2.87109 19.6387 3.125 19.8926 3.44727 19.8926ZM6.5332 22.7246C8.04688 22.7246 9.30664 21.9824 9.4043 20.8594H3.67188C3.74023 21.9824 5.00977 22.7246 6.5332 22.7246Z" />
        </svg>
        
        {/* 箭头图标 */}
        <svg
          className="think-arrow"
          viewBox="0 0 24 24"
          fill="none"
        >
          <polyline points="6 9 12 15 18 9"></polyline>
        </svg>

        <h3 className="think-title">
          {activelyThinking ? 'Thinking...' : getThinkingTimeText()}
        </h3>
      </div>
      
      <div
        ref={wrapperRef}
        className={`think-content ${isCollapsed ? 'collapsed' : 'expanded'}`}
      >
        <div
          ref={contentRef}
          className="think-text"
        >
          {thinking}
        </div>

        {/* 折叠时显示渐变遮罩 */}
        {isCollapsed && hasOverflow && (
          <div className="think-gradient" />
        )}
      </div>
    </div>
  );
}
