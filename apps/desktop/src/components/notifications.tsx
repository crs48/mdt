import { useCallback, useEffect, useState, type ReactNode } from "react";
import {
  createToaster,
  Toast,
  ToastClose,
  ToastDescription,
  ToastRegion,
  ToastTitle,
  type Toaster,
} from "@ui-sdk/react/toast";

export function useNotifications() {
  const [toaster] = useState(() => createToaster());
  useEffect(() => () => toaster.dismiss(), [toaster]);
  const setError = useCallback(
    (description: string) => {
      if (!description) return toaster.dismiss("error");
      toaster.error("Something needs attention", {
        id: "error",
        description,
        duration: Infinity,
      });
    },
    [toaster],
  );
  const setNotice = useCallback(
    (description: string) => {
      if (!description) return toaster.dismiss("notice");
      toaster.success("MDT", { id: "notice", description, duration: 7000 });
    },
    [toaster],
  );
  return { toaster, setError, setNotice };
}

export function Notifications({ toaster }: { toaster: Toaster<ReactNode> }) {
  return (
    <ToastRegion
      toaster={toaster}
      side="bottom"
      align="end"
      expanded
      maxVisible={2}
      aria-label="Notifications"
      className="notifications"
    >
      {() => (
        <Toast className="notification">
          <div className="min-w-0 flex-1">
            <ToastTitle className="text-xs font-semibold" />
            <ToastDescription className="mt-1 text-xs leading-relaxed" />
          </div>
          <ToastClose
            className="ui-button -m-1 flex size-8 shrink-0 items-center justify-center rounded-md hover:bg-muted"
            aria-label="Dismiss notification"
          >
            ×
          </ToastClose>
        </Toast>
      )}
    </ToastRegion>
  );
}
