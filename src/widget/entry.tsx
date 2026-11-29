import "../styles/setup";
import "../desk/desk.css";
import "./widget.css";
import React from "react";
import ReactDOM from "react-dom/client";
import { ToastProvider } from "../components/Toast";
import { Widget } from "./Widget";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ToastProvider>
      <Widget />
    </ToastProvider>
  </React.StrictMode>,
);
