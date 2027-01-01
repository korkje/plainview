// Moving between pages replaces only the content. The header and the menu of the
// docs stay where they are, so that nothing in them flickers.
import { swapFunctions } from "astro:transitions/client";

const find = <T extends Element>(selector: string, root: ParentNode = document) => root.querySelector<T>(selector);

// At once, so that a tap is answered before the page has arrived.
document.addEventListener("astro:before-preparation", (event) => choose(event.to.pathname));

document.addEventListener("astro:before-swap", (event) => {
  const next = event.newDocument;
  // Between two pages of the docs, this is the text beside the menu.
  const selector = find(".menu") && find(".menu", next) ? "main" : "#content";
  const content = find(selector);
  const newContent = find(selector, next);
  if (!content || !newContent) return;
  // The browser's own transition animates a picture of the page. In Safari on phones it
  // ends above the toolbar, so what is behind the toolbar would blink.
  event.viewTransition.ready.catch(() => {});
  event.viewTransition.skipTransition();
  event.swap = () => {
    swapFunctions.deselectScripts(next);
    swapFunctions.swapHeadElements(next);
    content.replaceWith(newContent);
    if (matchMedia("(prefers-reduced-motion: no-preference)").matches) {
      newContent.animate({ opacity: [0, 1] }, { duration: 180, easing: "ease-out" });
    }
  };
});

function choose(path: string) {
  const links = [...document.querySelectorAll<HTMLAnchorElement>(".pages a")];
  if (!links.some((link) => link.pathname === path)) return;
  for (const link of links) {
    if (link.pathname === path) {
      link.setAttribute("aria-current", "page");
      find(".pages-button span")!.textContent = link.textContent;
    } else {
      link.removeAttribute("aria-current");
    }
  }
  open(false);
}

const open = (isOpen: boolean) => find(".pages-button")?.setAttribute("aria-expanded", String(isOpen));

// On the document, because the menu comes and goes with the docs.
document.addEventListener("click", ({ target }) => {
  const button = (target as Element).closest(".pages-button");
  if (button) open(button.getAttribute("aria-expanded") === "false");
  else if (!(target as Element).closest(".pages")) open(false);
});
document.addEventListener("keydown", ({ key }) => {
  if (key !== "Escape" || find(".pages-button")?.getAttribute("aria-expanded") !== "true") return;
  open(false);
  find<HTMLElement>(".pages-button")!.focus();
});
