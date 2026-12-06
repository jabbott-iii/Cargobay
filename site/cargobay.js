// Copyright 2026 Joseph Anthony Abbott III
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

// The site's small enhancements (ADR-0030, ADR-0080): the run tabs on
// Demos and Plans; the filter on Features; and the roadmap's milestones,
// opened when a link names one of their tasks. Ported from Nadir's
// nadir.js, without its video handling. Every page works without this
// file: every run shows, one under the other, every feature shows, and
// every milestone opens when chosen.
(() => {
  'use strict';

  // ---------- Runs ----------
  const tabList = document.querySelector('[data-run-tabs]');
  const runs = [...document.querySelectorAll('[data-run]')];
  if (tabList && runs.length > 1) {
    const tabs = [...tabList.querySelectorAll('[role="tab"]')];

    // The runs become the tabs' panels.
    runs.forEach((run) => {
      run.setAttribute('role', 'tabpanel');
      run.setAttribute('aria-labelledby', `tab-${run.dataset.run}`);
    });

    const select = (index, focus) => {
      tabs.forEach((tab, i) => {
        const on = i === index;
        tab.classList.toggle('is-active', on);
        tab.setAttribute('aria-selected', String(on));
        tab.tabIndex = on ? 0 : -1;
      });
      runs.forEach((run, i) => {
        run.hidden = i !== index;
      });
      if (focus) tabs[index].focus();
    };

    tabs.forEach((tab, index) => {
      tab.addEventListener('click', () => select(index, false));
      tab.addEventListener('keydown', (event) => {
        const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
        if (event.key === 'Home' || event.key === 'End') {
          event.preventDefault();
          select(event.key === 'Home' ? 0 : tabs.length - 1, true);
        } else if (step) {
          event.preventDefault();
          select((index + step + tabs.length) % tabs.length, true);
        }
      });
    });

    tabList.hidden = false;
    select(0, false);
  }

  // ---------- Feature filter ----------
  // Shows the features whose text holds every word typed and whose status
  // the chips choose, and hides an area once none of its features show.
  // The panel stays hidden without this file, since it cannot work then.
  const filter = document.querySelector('[data-filter]');
  const items = [...document.querySelectorAll('[data-features] [data-item]')];
  if (filter && items.length) {
    const input = filter.querySelector('input');
    const status = filter.querySelector('[data-filter-status]');
    const chips = [...filter.querySelectorAll('[data-status-filter]')];
    const groups = [...document.querySelectorAll('[data-group]')];
    const empty = document.querySelector('[data-filter-empty]');
    const noun = `${filter.dataset.noun || 'item'}${items.length === 1 ? '' : 's'}`;
    // Each card's words, which hold its name, area, status, summary, and tasks.
    const words = new Map(items.map((item) => [
      item, item.textContent.toLowerCase().replace(/\s+/g, ' '),
    ]));
    let chosen = 'all';

    const apply = () => {
      const terms = input.value.toLowerCase().split(/\s+/).filter(Boolean);
      let shown = 0;
      items.forEach((item) => {
        const match = (chosen === 'all' || item.dataset.status === chosen)
          && terms.every((term) => words.get(item).includes(term));
        item.hidden = !match;
        if (match) shown += 1;
      });
      groups.forEach((group) => {
        group.hidden = !group.querySelector('[data-item]:not([hidden])');
      });
      chips.forEach((chip) => {
        const on = chip.dataset.statusFilter === chosen;
        chip.classList.toggle('is-active', on);
        chip.setAttribute('aria-pressed', String(on));
      });
      status.textContent = shown === items.length
        ? `${items.length} ${noun}`
        : `Showing ${shown} of ${items.length}`;
      if (empty) empty.hidden = shown > 0;
    };

    chips.forEach((chip) => chip.addEventListener('click', () => {
      chosen = chip.dataset.statusFilter;
      apply();
    }));
    input.addEventListener('input', apply);
    filter.hidden = false;
    apply();
  }

  // ---------- Roadmap ----------
  // A link to a task, such as one from a feature's card, opens the
  // milestone it is in, which is otherwise closed, and shows it.
  const reveal = () => {
    const id = decodeURIComponent(location.hash.slice(1));
    const target = id && document.getElementById(id);
    const details = target && target.closest('details');
    if (!details || details.open) return;
    details.open = true;
    target.scrollIntoView({ block: 'center' });
  };
  if (document.querySelector('.cb-stages')) {
    window.addEventListener('hashchange', reveal);
    reveal();
  }
})();
