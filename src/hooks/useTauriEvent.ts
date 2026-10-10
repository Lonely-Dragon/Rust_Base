/// React 无缝监听 Tauri 后端事件的轻量封装
///
/// 用法：
///   const status = useTauriEvent<string>("backend-ready");
///   // 或需要回调时：
///   useTauriEvent<string>("backend-ready", (payload) => { ... });
import { useEffect, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export function useTauriEvent<T>(
  event: string,
  handler?: (payload: T) => void,
): T | null {
  const [lastPayload, setLastPayload] = useState<T | null>(null);
  const handlerRef = useRef(handler);
  handlerRef.current = handler;

  useEffect(() => {
    let unlisten: UnlistenFn | undefined;
    let disposed = false;

    listen<T>(event, (e) => {
      setLastPayload(e.payload);
      handlerRef.current?.(e.payload);
    }).then((fn) => {
      // 组件已卸载时立即取消监听，避免泄漏
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [event]);

  return lastPayload;
}
