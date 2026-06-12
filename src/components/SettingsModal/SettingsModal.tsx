import { useState, useEffect, useCallback } from 'react';
import './SettingsModal.css';

/**
 * 设置窗口属性
 */
interface SettingsModalProps {
  isOpen: boolean;
  onClose: () => void;
}

/**
 * 设置项类型
 */
type ThemeType = 'auto' | 'light' | 'dark';
type LanguageType = 'zh-CN' | 'en-US';

/**
 * 设置窗口组件
 * 模态窗口，视觉效果与聊天窗口一致
 */
export default function SettingsModal({ isOpen, onClose }: SettingsModalProps) {
  // 主题设置
  const [theme, setTheme] = useState<ThemeType>('auto');
  // 通知设置
  const [notifications, setNotifications] = useState(true);
  // 语言设置
  const [language, setLanguage] = useState<LanguageType>('zh-CN');

  /**
   * 点击遮罩层关闭窗口
   */
  const handleOverlayClick = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      if (e.target === e.currentTarget) {
        onClose();
      }
    },
    [onClose]
  );

  /**
   * 键盘 ESC 关闭窗口
   */
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && isOpen) {
        onClose();
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isOpen, onClose]);

  /**
   * 保存设置
   */
  const handleSave = useCallback(() => {
    console.log('保存设置:', { theme, notifications, language });
    onClose();
  }, [theme, notifications, language, onClose]);

  return (
    <div
      className={`settings-overlay ${isOpen ? 'open' : ''}`}
      onClick={handleOverlayClick}
      aria-hidden={!isOpen}
    >
      <div className="settings-modal" role="dialog" aria-modal="true" aria-labelledby="settings-title">
        {/* 头部 - 与聊天窗口一致的渐变样式 */}
        <div className="settings-header">
          <span className="settings-title">设置</span>
          <button className="settings-close-btn" onClick={onClose} aria-label="关闭设置">
            ×
          </button>
        </div>

        {/* 内容区域 */}
        <div className="settings-content">
          {/* 主题设置 */}
          <div className="settings-item">
            <div className="settings-item-info">
              <span className="settings-item-label">主题</span>
              <span className="settings-item-description">选择界面主题风格</span>
            </div>
            <select
              className="settings-select"
              value={theme}
              onChange={e => setTheme(e.target.value as ThemeType)}
              aria-label="选择主题"
            >
              <option value="auto">跟随系统</option>
              <option value="light">浅色模式</option>
              <option value="dark">深色模式</option>
            </select>
          </div>

          {/* 通知设置 */}
          {/* <div className="settings-item">
            <div className="settings-item-info">
              <span className="settings-item-label">通知</span>
              <span className="settings-item-description">启用桌面通知提醒</span>
            </div>
            <div
              className={`toggle-switch ${notifications ? 'active' : ''}`}
              onClick={() => setNotifications(prev => !prev)}
              role="switch"
              aria-checked={notifications}
              aria-label="切换通知设置"
              tabIndex={0}
              onKeyDown={e => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  setNotifications(prev => !prev);
                }
              }}
            />
          </div> */}

          {/* 语言设置 */}
          <div className="settings-item">
            <div className="settings-item-info">
              <span className="settings-item-label">语言</span>
              <span className="settings-item-description">选择界面显示语言</span>
            </div>
            <select
              className="settings-select"
              value={language}
              onChange={e => setLanguage(e.target.value as LanguageType)}
              aria-label="选择语言"
            >
              <option value="zh-CN">简体中文</option>
              <option value="en-US">English</option>
            </select>
          </div>
        </div>

        {/* 底部 */}
        <div className="settings-footer">
          <button className="settings-save-btn" onClick={handleSave}>
            保存设置
          </button>
        </div>
      </div>
    </div>
  );
}
