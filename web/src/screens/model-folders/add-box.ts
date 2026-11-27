// "Type a folder path" with Add (S-20.41, the approved sketch). Workshop's
// frame is sandboxed without `allow-forms` (web/WORKSHOP-PANEL.md), so a
// form's submit never fires there: the box is a plain `div`, and Add and
// Enter in the box work by their own listeners. The typed path is cleared
// once `add` says so (staged, or already listed), unless more was typed
// meanwhile, and kept otherwise (a refusal, a 412). Built on the document
// it is given, as text only.

/** The box's placeholder (the approved sketch). */
export const ADD_PLACEHOLDER = "Type a folder path";

/** The box, and what greys Add while a change waits. */
export interface AddBox {
  readonly box: HTMLElement;
  busy(on: boolean): void;
}

/** The box on `doc`; `add` stages the typed text and says whether to clear it. */
export function addBox(doc: Document, add: (typed: string) => Promise<boolean>): AddBox {
  const box = doc.createElement("div");
  box.className = "rv-folders-add";
  const input = doc.createElement("input");
  input.className = "rv-folders-input";
  input.type = "text";
  input.placeholder = ADD_PLACEHOLDER;
  input.setAttribute("aria-label", ADD_PLACEHOLDER);
  input.spellcheck = false;
  input.autocomplete = "off";
  const button = doc.createElement("button");
  button.className = "rv-folders-btn2 rv-folders-addbtn";
  button.type = "button";
  button.textContent = "Add";
  box.append(input, button);

  const submit = (): void => {
    const typed = input.value;
    void add(typed).then((clear) => {
      if (clear && input.value === typed) {
        input.value = "";
      }
    });
  };
  button.addEventListener("click", submit);
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      submit();
    }
  });
  return {
    box,
    busy(on) {
      button.disabled = on;
    },
  };
}
