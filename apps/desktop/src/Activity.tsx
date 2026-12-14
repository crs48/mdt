import { useEffect, useState } from "react";
export type ActivityState = { started: number; step: string; detail: string };
export function Activity({ state }: { state: ActivityState }) {
  const [seconds, setSeconds] = useState(() =>
    Math.floor((Date.now() - state.started) / 1000),
  );
  useEffect(() => {
    const timer = setInterval(
      () => setSeconds(Math.floor((Date.now() - state.started) / 1000)),
      1000,
    );
    return () => clearInterval(timer);
  }, [state.started]);
  return (
    <div className="vd-activity" role="status">
      <span>{state.step}</span>
      <small>
        {state.detail}
        {seconds > 0 && <span aria-hidden> · {seconds}s</span>}
      </small>
    </div>
  );
}
