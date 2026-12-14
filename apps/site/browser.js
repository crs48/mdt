const dialog = document.querySelector("dialog");
document.querySelector("[data-follow]").addEventListener("click", (event) => {
  event.preventDefault();
  dialog.showModal();
});
function showPeople() {
  const more = document.querySelector("#more");
  if (more) more.hidden = false;
}
document.querySelector("[data-handoff]").addEventListener("click", showPeople);
for (const button of document.querySelectorAll("[data-copy]")) {
  button.addEventListener("click", async () => {
    const text = button.textContent;
    const url = new URL(button.dataset.copy, location.href).href;
    try {
      await navigator.clipboard.writeText(url);
      button.textContent = "Copied";
      if (dialog.contains(button)) showPeople();
      setTimeout(() => {
        button.textContent = text;
      }, 1800);
    } catch {
      window.prompt("Copy this address", url);
    }
  });
}
const updates = document.querySelector("#updates");
if (updates) {
  async function refresh() {
    try {
      if (document.hidden || dialog.open) return;
      const response = await fetch("latest.json", {
        cache: "no-store",
        signal: AbortSignal.timeout(12000),
      });
      if (!response.ok) return;
      const { stamp } = await response.json();
      if (stamp === updates.dataset.stamp) return;
      if (scrollY < 40 && !window.getSelection()?.toString()) location.reload();
      else {
        const link = document.createElement("a");
        link.href = "./";
        link.textContent = "Notes updated · Refresh ↑";
        updates.replaceChildren(link);
      }
    } catch {
      /* Keep the current reading position during outages. */
    } finally {
      setTimeout(refresh, 15000);
    }
  }
  setTimeout(refresh, 15000);
}
