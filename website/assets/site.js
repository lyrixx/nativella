// A few enhancements; every page works without them. The layout adds the
// "js" class to <html>, before the first paint.
document.addEventListener('DOMContentLoaded', () => {
    // Copy buttons on code blocks.
    if (navigator.clipboard) {
        for (const figure of document.querySelectorAll('figure.code')) {
            let caption = figure.querySelector('.code-caption');
            if (!caption) {
                caption = document.createElement('figcaption');
                caption.className = 'code-caption';
                figure.prepend(caption);
            }
            const button = document.createElement('button');
            button.type = 'button';
            button.className = 'code-copy';
            button.textContent = 'Copy';
            button.addEventListener('click', async () => {
                const code = figure.querySelector('pre');
                try {
                    await navigator.clipboard.writeText(code.innerText.replace(/\n$/, ''));
                    button.textContent = 'Copied';
                } catch {
                    // The browser refused: select the code, for Ctrl+C.
                    getSelection().selectAllChildren(code);
                    button.textContent = 'Selected';
                }
                setTimeout(() => { button.textContent = 'Copy'; }, 1500);
            });
            caption.append(button);
        }
    }

    // Code blocks: their scrollbar shows more while they scroll (site.css).
    for (const body of document.querySelectorAll('.code-body')) {
        let timer;
        body.addEventListener('scroll', () => {
            body.classList.add('is-scrolling');
            clearTimeout(timer);
            timer = setTimeout(() => body.classList.remove('is-scrolling'), 800);
        }, { passive: true });
    }

    // Tabs: a role="tablist" of buttons, each controlling a panel. Tab lists
    // with the same data-choice ("framework", "platform") follow each other,
    // and the choice is remembered.
    const remember = (choice, value) => {
        try {
            localStorage.setItem(`nativella:${choice}`, value);
        } catch {
            // Storage refused, as in private browsing: the choice lasts the page.
        }
    };
    const remembered = (choice) => {
        try {
            return localStorage.getItem(`nativella:${choice}`);
        } catch {
            return null;
        }
    };
    const lists = [...document.querySelectorAll('[role="tablist"]')];
    const selectors = new Map();

    for (const list of lists) {
        const tabs = [...list.querySelectorAll('[role="tab"]')];
        const select = (selected) => {
            for (const tab of tabs) {
                const active = tab === selected;
                tab.setAttribute('aria-selected', String(active));
                tab.tabIndex = active ? 0 : -1;
                document.getElementById(tab.getAttribute('aria-controls')).hidden = !active;
            }
        };
        const choose = (tab) => {
            const choice = list.dataset.choice;
            if (!choice || !tab.dataset.value) {
                select(tab);
                return;
            }
            remember(choice, tab.dataset.value);
            for (const follower of lists.filter((other) => other.dataset.choice === choice)) {
                selectors.get(follower)(tab.dataset.value);
            }
        };
        selectors.set(list, (value) => {
            const tab = tabs.find((candidate) => candidate.dataset.value === value);
            if (tab) select(tab);
        });
        list.addEventListener('click', (event) => {
            const tab = event.target.closest('[role="tab"]');
            if (tab) choose(tab);
        });
        list.addEventListener('keydown', (event) => {
            const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
            if (!step) return;
            const next = tabs[(tabs.indexOf(document.activeElement) + step + tabs.length) % tabs.length];
            choose(next);
            next.focus();
        });
        select(tabs.find((tab) => tab.getAttribute('aria-selected') === 'true') ?? tabs[0]);
    }

    // The platform of the visitor, unless they picked one.
    const linux = /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
    const defaults = { platform: linux ? 'linux' : null };
    for (const list of lists) {
        const choice = list.dataset.choice;
        const value = choice ? remembered(choice) ?? defaults[choice] : null;
        if (value) selectors.get(list)(value);
    }
});
