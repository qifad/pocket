import "../styles/setup";
import "./capture.css";
import React from "react";
import ReactDOM from "react-dom/client";
import { Capture } from "./Capture";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Capture />
  </React.StrictMode>,
);
