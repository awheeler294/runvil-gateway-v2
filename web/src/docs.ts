// The `/docs` page's start (E-2.4, decision 520). Like main.ts it imports
// only core: the build's docs entry imports every screen's and part's
// register.ts before this file, and the page draws only the parts and screens marked
// for it (the notices and the API view, the same code as the API screen).

import "./core/core.css";
import "./core/docs.css";

import { startDocs } from "./core/docs.ts";

startDocs();
