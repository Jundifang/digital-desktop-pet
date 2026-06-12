/**
 * Copyright(c) Live2D Inc. All rights reserved.
 *
 * Use of this source code is governed by the Live2D Open Software license
 * that can be found at https://www.live2d.com/eula/live2d-open-software-license-agreement_en.html.
 */

import { useEffect, useRef } from 'react';
import { CubismFramework, Option } from '@framework/live2dcubismframework';
import { LAppPal } from './lapppal';
import { LAppSubdelegate } from './lappsubdelegate';
import * as LAppDefine from './lappdefine';

/**
 * Live2D应用程序入口组件
 * 负责初始化和清理Live2D应用程序，并渲染模型
 */
export default function Live2DEntrance() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const subdelegateRef = useRef<LAppSubdelegate | null>(null);
  const animationFrameRef = useRef<number | null>(null);
  const isInitializedRef = useRef(false);

  // 事件监听函数引用
  const pointBeganEventListenerRef = useRef<(e: PointerEvent) => void>(null);
  const pointMovedEventListenerRef = useRef<(e: PointerEvent) => void>(null);
  const pointEndedEventListenerRef = useRef<(e: PointerEvent) => void>(null);
  const pointCancelEventListenerRef = useRef<(e: PointerEvent) => void>(null);
  const contextMenuEventListenerRef = useRef<(e: Event) => void>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    let subdelegate: LAppSubdelegate | null = null;

    /**
     * ポインタがアクティブになるときに呼ばれる
     */
    const onPointerBegan = (e: PointerEvent): void => {
      if (subdelegateRef.current) {
        subdelegateRef.current.onPointBegan(e.pageX, e.pageY);
      }
    };

    /**
     * ポインタが動いたら呼ばれる
     */
    const onPointerMoved = (e: PointerEvent): void => {
      if (subdelegateRef.current) {
        subdelegateRef.current.onPointMoved(e.pageX, e.pageY);
      }
    };

    /**
     * ポインタがアクティブでなくなったときに呼ばれる
     */
    const onPointerEnded = (e: PointerEvent): void => {
      if (subdelegateRef.current) {
        subdelegateRef.current.onPointEnded(e.pageX, e.pageY);
      }
    };

    /**
     * ポインタがキャンセルされると呼ばれる
     */
    const onPointerCancel = (e: PointerEvent): void => {
      if (subdelegateRef.current) {
        subdelegateRef.current.onTouchCancel(e.pageX, e.pageY);
      }
    };

    /**
     * イベントリスナーを設定する
     */
    const initializeEventListener = (): void => {
      pointBeganEventListenerRef.current = onPointerBegan;
      pointMovedEventListenerRef.current = onPointerMoved;
      pointEndedEventListenerRef.current = onPointerEnded;
      pointCancelEventListenerRef.current = onPointerCancel;

      // ポインタ関連コールバック関数登録
      canvas.addEventListener('pointerdown', pointBeganEventListenerRef.current, {
        passive: true
      });
      canvas.addEventListener('pointermove', pointMovedEventListenerRef.current, {
        passive: true
      });
      canvas.addEventListener('pointerup', pointEndedEventListenerRef.current, {
        passive: true
      });
      canvas.addEventListener('pointercancel', pointCancelEventListenerRef.current, {
        passive: true
      });

      // 右键菜单を無効化
      const onContextMenu = (e: Event): void => {
        e.preventDefault();
        e.stopPropagation();
      };
      contextMenuEventListenerRef.current = onContextMenu;
      canvas.addEventListener('contextmenu', contextMenuEventListenerRef.current);
    };

    /**
     * イベントリスナーを解除する
     */
    const releaseEventListener = (): void => {
      if (pointBeganEventListenerRef.current) {
        canvas.removeEventListener('pointerdown', pointBeganEventListenerRef.current);
        pointBeganEventListenerRef.current = null;
      }
      if (pointMovedEventListenerRef.current) {
        canvas.removeEventListener('pointermove', pointMovedEventListenerRef.current);
        pointMovedEventListenerRef.current = null;
      }
      if (pointEndedEventListenerRef.current) {
        canvas.removeEventListener('pointerup', pointEndedEventListenerRef.current);
        pointEndedEventListenerRef.current = null;
      }
      if (pointCancelEventListenerRef.current) {
        canvas.removeEventListener('pointercancel', pointCancelEventListenerRef.current);
        pointCancelEventListenerRef.current = null;
      }
      if (contextMenuEventListenerRef.current) {
        canvas.removeEventListener('contextmenu', contextMenuEventListenerRef.current);
        contextMenuEventListenerRef.current = null;
      }
    };

    const initialize = () => {
      if (isInitializedRef.current) return;

      try {
        LAppPal.updateTime();

        const cubismOption = new Option();
        cubismOption.logFunction = LAppPal.printMessage;
        cubismOption.loggingLevel = LAppDefine.CubismLoggingLevel;
        CubismFramework.startUp(cubismOption);
        CubismFramework.initialize();

        subdelegate = new LAppSubdelegate();
        if (subdelegate.initialize(canvas)) {
          subdelegateRef.current = subdelegate;
          isInitializedRef.current = true;

          // 将 subdelegate 暴露到 window 对象上，供其他组件使用
          (window as any).__live2d_subdelegate__ = subdelegate;

          // イベントリスナーを初期化
          initializeEventListener();

          const loop = () => {
            if (subdelegateRef.current && isInitializedRef.current) {
              LAppPal.updateTime();
              subdelegateRef.current.update();
              animationFrameRef.current = requestAnimationFrame(loop);
            }
          };
          loop();
        } else {
          console.error('Failed to initialize Live2D subdelegate');
        }
      } catch (error) {
        console.error('Failed to initialize Live2D:', error);
      }
    };

    const cleanup = () => {
      try {
        // イベントリスナーを解除
        releaseEventListener();

        if (animationFrameRef.current) {
          cancelAnimationFrame(animationFrameRef.current);
          animationFrameRef.current = null;
        }

        if (subdelegateRef.current) {
          try {
            subdelegateRef.current.release();
          } catch (error) {
            console.error('Error releasing subdelegate:', error);
          }
          subdelegateRef.current = null;
        }

        // 清理 window 对象上的引用
        (window as any).__live2d_subdelegate__ = null;

        if (isInitializedRef.current) {
          try {
            CubismFramework.dispose();
          } catch (error) {
            console.error('Error disposing CubismFramework:', error);
          }
          isInitializedRef.current = false;
        }
      } catch (error) {
        console.error('Error during cleanup:', error);
      }
    };

    initialize();

    return () => {
      cleanup();
    };
  }, []);

  return (
    <canvas
      ref={canvasRef}
      data-tauri-drag-region
      style={{
        width: '100%',
        height: '100%',
        display: 'block',
        position: 'absolute',
        top: 0,
        left: 0,
        zIndex: 1,
      }}
    />
  );
}
