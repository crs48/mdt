import site from "../site.config.json";

const path = location.pathname.replace(/\/$/, "");
if (path === "/reader" || path.startsWith("/p/")) {
  document.title = "MDT — Markdown Tweet";
  import("./main.tsx");
} else {
  document.title = site.name + " — Between calls";
  const content = document.getElementById("community").content.cloneNode(true);
  for (const element of content.querySelectorAll("[data-site-name]")) {
    element.textContent = site.name;
  }
  document.getElementById("root").append(content);
  Promise.all([
    import("./community.css"),
    import("./feed-lab.jsx"),
    import("./cohere.js"),
  ]).then(() => {
    // The requested section only exists after the template has mounted.
    const fragment = location.hash.slice(1);
    const target = document.getElementById(
      /^round=[0-3]{6}$/.test(fragment) ? "cohere" : fragment,
    );
    if (target) target.scrollIntoView({ behavior: "instant" });
  });
}
