import "@fontsource-variable/inter";
import { createRoot } from "react-dom/client";
import { KeyTips } from "./KeyTips";
import { App } from "./App";
import { Onboarding } from "./Onboarding";
import "./style.css";
import "./workspace.css";
import "./social.css";
import "katex/dist/katex.min.css";
createRoot(document.getElementById("root")!).render(
  <>
    <KeyTips />
    <Onboarding>
      {(state, resume) => <App onboarding={state} onSetup={resume} />}
    </Onboarding>
  </>,
);
