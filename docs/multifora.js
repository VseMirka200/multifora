(() => {
  "use strict";

  function initializeNavigation() {
    const bar = document.getElementById("menu-bar");
    if (!bar || bar.querySelector(".mf-topnav")) return;

    // GitHub Pages hosts this project below /multifora/; mdbook serve uses /.
    const base = location.pathname.startsWith("/multifora/") ? "/multifora/" : "/";
    const pathname = location.pathname;
    const home = pathname === base || pathname === base + "index.html";
    const items = [
      {label: "Главная", href: base, active: home && !location.hash, match: () => home && !location.hash},
      {label: "Возможности", href: base + "#features", match: () => home && location.hash === "#features"},
      {label: "Руководство", href: base + "guide/quick-start.html", match: () => pathname.includes("/guide/") && !pathname.includes("/guide/conversion.html")},
      {label: "Форматы", href: base + "guide/conversion.html", match: () => pathname.includes("/guide/conversion.html")},
      {label: "Помощь", href: base + "user/troubleshooting.html", match: () => pathname.includes("/user/") || pathname.includes("/reference/")},
      {label: "Разработка", href: base + "development/contributing.html", match: () => pathname.includes("/development/") || pathname.includes("/architecture.html")}
    ];

    const nav = document.createElement("nav");
    nav.className = "mf-topnav";
    nav.setAttribute("aria-label", "Основная навигация");

    for (const item of items) {
      const link = document.createElement("a");
      link.href = item.href;
      link.textContent = item.label;
      if (item.match()) link.setAttribute("aria-current", "page");
      nav.append(link);
    }

    const rightButtons = bar.querySelector(".right-buttons");
    if (rightButtons) bar.insertBefore(nav, rightButtons);
    else bar.append(nav);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initializeNavigation, {once: true});
  } else {
    initializeNavigation();
  }
})();
