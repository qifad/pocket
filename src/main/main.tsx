import "../styles/setup";
import "../desk/desk.css";
import "./main.css";
import React from "react";
import ReactDOM from "react-dom/client";
import { installSpotlight } from "../lib/motion";
import { App } from "./App";

installSpotlight();
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
