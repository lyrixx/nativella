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
            const keys = list.getAttribute('aria-orientation') === 'vertical'
                ? { ArrowDown: 1, ArrowUp: -1 }
                : { ArrowRight: 1, ArrowLeft: -1 };
            const step = keys[event.key];
            if (!step) return;
            event.preventDefault();
            const next = tabs[(tabs.indexOf(document.activeElement) + step + tabs.length) % tabs.length];
            choose(next);
            next.focus();
        });
        select(tabs.find((tab) => tab.getAttribute('aria-selected') === 'true') ?? tabs[0]);
    }

    // The panel of an example sticks at the middle of the window: its height places it.
    for (const panel of document.querySelectorAll('.example-panel')) {
        new ResizeObserver(([entry]) => {
            panel.style.setProperty('--panel-height', `${entry.borderBoxSize[0].blockSize}px`);
        }).observe(panel);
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

// The window of the hero: its File menu plays the MenuItemClicked listener of
// the home page. PHP opens a save dialog, exports, sends a notification, and
// the runtime logs the event request when it ends, the dialog included: a
// dialog holds the PHP thread. Without JavaScript, the menu stays disabled.
document.addEventListener('DOMContentLoaded', () => {
    const win = document.querySelector('.app-window');
    if (!win) return;

    const button = win.querySelector('.app-menu-button');
    const menu = document.getElementById(button.getAttribute('aria-controls'));
    const items = [...menu.querySelectorAll('[role="menuitem"]')];
    const dialog = win.querySelector('.app-dialog');
    const answers = [...dialog.querySelectorAll('[data-answer]')];
    const log = document.querySelector('.app-terminal pre');
    const toast = document.querySelector('.app-toast');
    // Emptied, so that screen readers announce it when it fills.
    const notification = toast.innerHTML;
    toast.replaceChildren();
    let started = 0;
    let hideToast;

    const openMenu = () => {
        menu.hidden = false;
        button.setAttribute('aria-expanded', 'true');
        items[0].focus();
    };
    const closeMenu = (focusButton) => {
        menu.hidden = true;
        button.setAttribute('aria-expanded', 'false');
        if (focusButton) button.focus();
    };

    button.disabled = false;
    button.addEventListener('click', () => (menu.hidden ? openMenu() : closeMenu(true)));
    button.addEventListener('keydown', (event) => {
        if (event.key === 'ArrowDown') {
            event.preventDefault();
            openMenu();
        }
    });
    menu.addEventListener('keydown', (event) => {
        const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
        if (step) {
            event.preventDefault();
            items[(items.indexOf(document.activeElement) + step + items.length) % items.length].focus();
        } else if (event.key === 'Escape') {
            closeMenu(true);
        } else if (event.key === 'Tab') {
            closeMenu(false);
        }
    });
    document.addEventListener('click', (event) => {
        if (!menu.hidden && !event.target.closest('.app-menu')) closeMenu(false);
    });

    menu.querySelector('[data-action="export"]').addEventListener('click', () => {
        closeMenu(false);
        clearTimeout(hideToast);
        toast.classList.remove('is-shown');
        started = performance.now();
        win.classList.add('has-dialog');
        dialog.hidden = false;
        dialog.querySelector('.is-default').focus();
    });

    const answer = (saved) => {
        dialog.hidden = true;
        win.classList.remove('has-dialog');

        // One line in, and the oldest line after the command out, so that
        // the terminal keeps its height. No element spans two lines.
        const lines = log.innerHTML.split('\n').map((html) => html.replace('<span class="log-new">', '<span>'));
        lines.splice(1, 1);
        lines.push('<span class="log-new"><span class="log-tag log-php">[php]</span> POST php://localhost/_nativella/event 204 '
            + `<b>${(performance.now() - started).toFixed(1)} ms</b></span>`);
        log.innerHTML = lines.join('\n');

        if (saved) {
            // Hidden by now: emptied, then filled, it is announced again.
            toast.replaceChildren();
            requestAnimationFrame(() => {
                toast.innerHTML = notification;
                toast.classList.add('is-shown');
            });
            // It goes away, as the notifications of the system do.
            hideToast = setTimeout(() => toast.classList.remove('is-shown'), 6000);
        }
        button.focus();
    };
    dialog.addEventListener('click', (event) => {
        const choice = event.target.closest('[data-answer]');
        if (choice) answer(choice.dataset.answer === 'save');
    });
    dialog.addEventListener('keydown', (event) => {
        if (event.key === 'Escape') {
            answer(false);
        } else if (event.key === 'Tab') {
            // The dialog is modal: the focus stays on its two buttons.
            event.preventDefault();
            answers[(answers.indexOf(document.activeElement) + 1) % answers.length].focus();
        }
    });
});
