import { usePet } from '../context/PetContext';
import { ModelDir } from '../services/live2d/lappdefine';

/**
 * 设置页面组件
 */
export default function SettingsPage() {
  const { state, dispatch } = usePet();

  const handleModelChange = (modelIndex: number) => {
    dispatch({ type: 'SET_LIVE2D_MODEL', payload: modelIndex });
  };

  return (
    <div className="settings-page">
      <h1>设置</h1>
      
      <div className="setting-section">
        <h2>Live2D模型</h2>
        <div className="model-selector">
          {ModelDir.map((modelName, index) => (
            <button
              key={index}
              className={`model-button ${state.live2d.modelIndex === index ? 'active' : ''}`}
              onClick={() => handleModelChange(index)}
            >
              {modelName}
            </button>
          ))}
        </div>
      </div>

      <div className="setting-section">
        <h2>模型状态</h2>
        <p>当前模型: {ModelDir[state.live2d.modelIndex]}</p>
        <p>加载状态: {state.live2d.isLoaded ? '已加载' : '未加载'}</p>
      </div>
    </div>
  );
}
