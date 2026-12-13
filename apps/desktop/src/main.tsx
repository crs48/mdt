import "@fontsource-variable/inter";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Onboarding } from "./Onboarding";
import "./style.css";
import "./workspace.css";
import "./social.css";
import "katex/dist/katex.min.css";
createRoot(document.getElementById("root")!).render(
  <Onboarding>
    {(state, resume) => <App onboarding={state} onSetup={resume} />}
  </Onboarding>,
);
