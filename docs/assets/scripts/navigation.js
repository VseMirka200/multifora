(() => {
  const navigation = document.querySelector(".layout > aside nav");
  if (!navigation) return;

  const docsRoot = new URL("../../", document.currentScript.src);
  const local = (path) => new URL(path, docsRoot).href;
  const currentPath = new URL(window.location.href).pathname.replace(/\/$/, "");
  const groups = [
    ["Руководство", [["Быстрый старт", "guide/quick-start.html"], ["Установка и обновление", "guide/install.html"], ["Переименование", "guide/rename.html"], ["Конвертация", "guide/conversion.html"], ["Объединение и сжатие", "guide/optimize.html"]]],
    ["Помощь", [["Настройки", "reference/settings.html"], ["Проблемы и решения", "reference/troubleshooting.html"], ["Сообщить об ошибке", "https://github.com/VseMirka200/multifora/issues/new/choose"], ["Связаться по почте", "mailto:vsemirka200@bk.ru"]]],
    ["Проект", [
      ["Участие в разработке", "https://github.com/VseMirka200/multifora/blob/main/docs/development/contributing.md"],
      ["Кодекс поведения", "https://github.com/VseMirka200/multifora/blob/main/docs/project/code-of-conduct.md"],
      ["Безопасность", "https://github.com/VseMirka200/multifora/blob/main/docs/project/security.md"],
      ["Поддержка", "https://github.com/VseMirka200/multifora/blob/main/docs/user/support.md"],
      ["Выпуск версии", "https://github.com/VseMirka200/multifora/blob/main/docs/development/contributing.md#выпуск-версии"],
      ["Журнал изменений", "https://github.com/VseMirka200/multifora/blob/main/docs/project/changelog.md"],
    ]],
  ];
  const link = ([label, path]) => {
    const href = /^(?:https?:|mailto:)/i.test(path) ? path : local(path);
    const active = !href.startsWith("mailto:") && new URL(href).pathname.replace(/\/$/, "") === currentPath;
    return `<a${active ? ' class="active" aria-current="page"' : ""} href="${href}">${label}</a>`;
  };

  navigation.className = "site-nav";
  navigation.setAttribute("aria-label", "Навигация по документации");
  navigation.innerHTML = `<a href="${local("index.html")}">Начало</a><a href="https://github.com/VseMirka200/multifora/releases/latest">Скачать</a>${groups.map(([label, links]) => `<details class="nav-group" open><summary>${label}</summary><div class="nav-group-links">${links.map(link).join("")}</div></details>`).join("")}`;

  const dialog = document.querySelector("#search-dialog");
  if (!dialog) return;

  const input = dialog.querySelector("#search-input");
  const results = dialog.querySelector("#results");
  const sections = groups.flatMap(([, links]) => links);

  function render(query = "") {
    const normalized = query.toLowerCase();
    const matches = sections.filter(([label]) => label.toLowerCase().includes(normalized));
    results.innerHTML = matches.map(link).join("") || "<span>Ничего не найдено.</span>";
  }

  function openSearch() {
    render(input.value);
    if (!dialog.open) dialog.showModal();
    input.focus();
  }

  document.querySelectorAll("[data-open-search]").forEach((button) => button.addEventListener("click", openSearch));
  dialog.querySelector("[data-close-search]").addEventListener("click", () => dialog.close());
  input.addEventListener("input", (event) => render(event.target.value));
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) dialog.close();
  });
  document.addEventListener("keydown", (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      openSearch();
    }
  });
})();
