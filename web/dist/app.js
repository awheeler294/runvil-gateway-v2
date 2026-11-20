(() => {
  // src/core/index.ts
  function start() {
    document.documentElement.dataset["ready"] = "true";
  }

  // src/main.ts
  start();
})();
