import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import Harness from "./harness";
import "./tokens.css";
import "./styles.css";
import "./components.css";

// The component harness (foundation card 0b) renders at
// /?harness for screenshot grading; every other path is the
// product.
const isHarness = new URLSearchParams(window.location.search).has("harness");

createRoot(document.getElementById("root")!).render(
  <StrictMode>{isHarness ? <Harness /> : <App />}</StrictMode>,
);
