import { PetMode } from "../types/pet";
import "./ModeIndicator.css";

interface ModeIndicatorProps {
  mode: PetMode;
  onModeChange: (mode: PetMode) => void;
}

const MODE_INFO = {
  study: {
    label: "学习模式",
    icon: "📚",
    color: "#4caf50",
    description: "工具栏启用，气泡建议启用",
  },
  idle: {
    label: "摸鱼模式",
    icon: "😌",
    color: "#2196f3",
    description: "工具栏禁用，气泡建议禁用",
  },
  listening: {
    label: "聆听中",
    icon: "👂",
    color: "#ff9800",
    description: "正在听取语音输入",
  },
  speaking: {
    label: "说话中",
    icon: "💬",
    color: "#e91e63",
    description: "正在播放语音回复",
  },
};

export default function ModeIndicator({ mode, onModeChange }: ModeIndicatorProps) {
  const handleToggle = () => {
    const newMode = mode === "study" ? "idle" : "study";
    onModeChange(newMode);
  };

  const currentInfo = MODE_INFO[mode];

  return (
    <div className="mode-indicator">
      <div 
        className="mode-badge"
        style={{ backgroundColor: currentInfo.color }}
      >
        <span className="mode-icon">{currentInfo.icon}</span>
        <span className="mode-label">{currentInfo.label}</span>
      </div>
      <button className="mode-toggle" onClick={handleToggle}>
        切换模式 (Ctrl+M)
      </button>
      <div className="mode-description">
        {currentInfo.description}
      </div>
    </div>
  );
}
