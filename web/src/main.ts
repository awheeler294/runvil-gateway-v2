// The page's start (R-71, R-91). It imports only core: the build's virtual
// entry imports every screen's and part's register.ts before this file, so
// they have all signed up by the time the page starts.

import { start } from "./core/index.ts";

start();
