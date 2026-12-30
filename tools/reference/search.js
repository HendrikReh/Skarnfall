"use strict";

const search = document.querySelector("#search");
const query = document.querySelector("#query");
const matches = document.querySelector("#matches");
const results = document.querySelector("#results");
const statusLine = document.querySelector("#status");
const browse = document.querySelector("#browse");
const chapters = document.querySelector("#chapters");

function rank(section, words) {
  const title = section.title.toLowerCase();
  const heading = section.heading.toLowerCase();
  const body = section.text.toLowerCase();
  let score = 0;
  for (const word of words) {
    if (heading.includes(word)) score += 5;
    else if (title.includes(word)) score += 2;
    else if (body.includes(word)) score++;
    else return 0;
  }
  return score;
}

function result(section, words) {
  const link = document.createElement("a");
  link.href = section.url;
  const heading = document.createElement("strong");
  heading.textContent = section.heading === section.title ? section.title : section.title + " › " + section.heading;
  const snippet = document.createElement("span");
  const text = section.text;
  const start = Math.max(0, text.toLowerCase().indexOf(words[0]) - 38);
  snippet.textContent = (start ? "…" : "") + text.slice(start, start + 138) + (text.length > start + 138 ? "…" : "");
  link.append(heading, snippet);
  return link;
}

function showResults() {
  const words = query.value.toLowerCase().trim().split(/\s+/).filter(Boolean);
  results.replaceChildren();
  matches.hidden = !words.length;
  if (matches.hidden) return;
  const found = sections.map(section => ({section, score: rank(section, words)}))
    .filter(item => item.score).sort((a, b) => b.score - a.score);
  statusLine.textContent = found.length ? found.length + (found.length === 1 ? " section" : " sections") :
    "No matches. Try a shorter search.";
  for (const item of found) results.append(result(item.section, words));
  matches.scrollTop = 0;
}

query.addEventListener("input", showResults);
query.addEventListener("focus", () => {
  menu(false);
  showResults();
});
search.addEventListener("focusout", event => {
  if (!search.contains(event.relatedTarget)) matches.hidden = true;
});
results.addEventListener("click", () => { matches.hidden = true; });
search.addEventListener("keydown", event => {
  const active = event.target;
  if (event.key === "Escape") {
    query.value = "";
    query.focus();
    showResults();
  } else if (event.key === "Enter" && active === query) {
    results.firstElementChild?.click();
  } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    if (active === query) {
      (event.key === "ArrowDown" ? results.firstElementChild : results.lastElementChild)?.focus();
    } else {
      const next = event.key === "ArrowDown" ? active.nextElementSibling : active.previousElementSibling;
      (next || query).focus();
    }
  }
});

function menu(open) {
  browse.setAttribute("aria-expanded", String(open));
  chapters.classList.toggle("open", open);
  if (open) chapters.querySelector("[aria-current]")?.focus();
}

browse.addEventListener("click", () => menu(!chapters.classList.contains("open")));
chapters.addEventListener("focusout", event => {
  if (event.relatedTarget && !chapters.contains(event.relatedTarget) && event.relatedTarget !== browse) menu(false);
});
document.addEventListener("keydown", event => {
  if (event.key === "/" && event.target !== query && !event.ctrlKey && !event.metaKey && !event.altKey) {
    event.preventDefault();
    menu(false);
    query.focus();
    query.select();
  }
  if (event.key === "Escape" && chapters.classList.contains("open")) {
    menu(false);
    browse.focus();
  }
});
document.documentElement.classList.add("enhanced");
browse.hidden = false;
if (typeof sections !== "undefined") search.hidden = false;
