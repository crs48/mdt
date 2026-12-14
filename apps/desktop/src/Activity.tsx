import { Shimmer } from "./components/ai-elements/shimmer";
import {
  Task,
  TaskTrigger,
  TaskItem,
  TaskContent,
} from "./components/ai-elements/task";
import { useEffect, useState } from "react";
export type ActivityState = {
  started: number;
  step: string;
  detail: string;
  previous?: string[];
};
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
  const line = (
    <div className="vd-activity" role="status">
      <Shimmer>{state.step}</Shimmer>
      <small>
        {state.detail}
        {seconds > 0 && <span aria-hidden> · {seconds}s</span>}
      </small>
    </div>
  );
  if (!state.previous?.length) return line;
  return (
    <Task>
      <TaskTrigger aria-label="Activity details">{line}</TaskTrigger>
      <TaskContent>
        {state.previous.map((step, i) => (
          <TaskItem key={i}>{step.replace(/…$/, "")}</TaskItem>
        ))}
      </TaskContent>
    </Task>
  );
}
