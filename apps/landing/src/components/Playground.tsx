import * as Tabs from '@radix-ui/react-tabs';
import { useEffect, useRef, useState } from 'react';
import { channelPosts, channels, people, polls, tally, type Person } from '../lib/playground';
import MusicBox from './MusicBox';
import '../styles/playground.css';

const demos = [
  {
    id: 'questions',
    title: 'Questions',
    description: 'Answer a poll. Find out who agrees.',
    scene: 'poll',
    heading: 'Sample poll',
    icon: 'M4 4h16a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H9l-6 4V5a1 1 0 0 1 1-1ZM8 13v-2m4 2V8m4 5v-3',
  },
  {
    id: 'channels',
    title: 'Channels',
    description: 'Find posts by tag and save favorites.',
    scene: 'feed',
    heading: 'Public tags',
    icon: 'M10 3 6 21M18 3l-4 18M4 9h17M3 15h17',
  },
  {
    id: 'vibe',
    title: 'Vibe AI',
    description: 'Catch up, draft replies and chart polls.',
    scene: 'vibe',
    heading: 'Vibe · Example responses',
    icon: 'M10 4c.8 7 1.3 8 8 9-6.7.8-7.2 2-8 9-.8-7-1.3-8.2-8-9 6.7-1 7.2-2 8-9ZM19 2v6m-3-3h6',
  },
];

function Avatar({ person }: { person: Person }) {
  const { color, base } = people[person];
  return (
    <svg viewBox="0 0 36 36" width="31" height="31" aria-hidden="true">
      <circle cx="18" cy="18" r="17.5" fill={base} stroke={color} strokeOpacity=".35" />
      {[0, 72, 144, 216, 288].map(angle => (
        <g key={angle} fill={color} transform={`rotate(${angle - 13} 18 18)`}>
          {person === 'Mira' ? (
            <ellipse cx="18" cy="10" rx="3.25" ry="5.9" />
          ) : (
            <path d={person === 'Rae' ? 'M18 4 23 10 18 15 13 10Z' : 'M18 3 21 15 15 15Z'} />
          )}
        </g>
      ))}
    </svg>
  );
}

function Copy({ value, label }: { value: string; label: string }) {
  const [message, setMessage] = useState('');
  const fallback = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (!message) return;
    const timer = setTimeout(() => setMessage(''), 3000);
    return () => clearTimeout(timer);
  }, [message]);
  async function copy() {
    try {
      await navigator.clipboard.writeText(value);
      setMessage('Copied ✓');
    } catch {
      fallback.current?.select();
      setMessage('Text selected');
    }
  }
  return (
    <>
      <textarea ref={fallback} readOnly value={value} className="sr-only" aria-label={label} tabIndex={-1} />
      <button
        className="lab-link lab-copy"
        disabled={!value.trim()}
        type="button"
        onClick={copy}
        aria-live="polite"
        aria-label={message || label}
        title={message || label}
      >
        {!message && (
          <svg
            aria-hidden="true"
            width="16"
            height="16"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.7"
          >
            <rect x="8" y="8" width="13" height="13" rx="2" />
            <path d="M15 5V4a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h1" />
          </svg>
        )}
        {message || <span>{label}</span>}
      </button>
    </>
  );
}

type Results = ReturnType<typeof tally>;
function PollView({ poll, results }: { poll: (typeof polls)[number]; results: Results }) {
  const [table, showTable] = useState(false);
  const { total, counts, percentages } = results;
  const first = (counts[0] / total) * 100;
  const second = ((counts[0] + counts[1]) / total) * 100;
  return (
    <div className="lab-report">
      <div className="lab-view-heading">
        <span>Poll report · {total} votes</span>
        <button type="button" className="lab-link" onClick={() => showTable(!table)}>
          {table ? 'Show chart' : 'Show table'}
        </button>
      </div>
      <h3>{poll.prompt}</h3>
      {table ? (
        <table aria-label="Sample poll results">
          <thead>
            <tr>
              <th>Answer</th>
              <th>Votes</th>
              <th>Share</th>
            </tr>
          </thead>
          <tbody>
            {poll.choices.map(([choice], i) => (
              <tr key={choice}>
                <th scope="row">{choice}</th>
                <td>{counts[i]}</td>
                <td>{percentages[i]}%</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <div className="lab-chart">
          <div
            className="lab-ring"
            aria-hidden="true"
            style={{
              background: `conic-gradient(var(--slice1) 0 ${first}%, var(--slice2) ${first}% ${second}%, var(--slice3) ${second}% 100%)`,
            }}
          >
            <span>{total}</span>
          </div>
          <ul>
            {poll.choices.map(([choice], i) => (
              <li key={choice}>
                <i aria-hidden="true" />
                {choice} <strong>{percentages[i]}%</strong>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

const tasks = ['Catch up', 'Draft a reply', 'Chart a poll'] as const;
type Task = (typeof tasks)[number];

export default function Playground() {
  const [tab, setTab] = useState('questions');
  const [vertical, setVertical] = useState(true);
  const [current, setCurrent] = useState(0);
  const [votes, setVotes] = useState<Partial<Record<number, number>>>({});
  const [topic, setTopic] = useState(0);
  const [saved, setSaved] = useState<string[]>([]);
  const [onlySaved, setOnlySaved] = useState(false);
  const [task, setTask] = useState<Task>('Catch up');
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const section = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const wide = matchMedia('(min-width: 801px)');
    function resize() {
      setVertical(wide.matches);
    }
    function fromHash() {
      const id = location.hash.slice(1);
      if (demos.some(d => d.id === id)) setTab(id);
    }
    resize();
    fromHash();
    window.addEventListener('hashchange', fromHash);
    wide.addEventListener('change', resize);
    return () => {
      window.removeEventListener('hashchange', fromHash);
      wide.removeEventListener('change', resize);
    };
  }, []);

  function select(id: string) {
    setTab(id);
    if (demos.some(d => location.hash === '#' + d.id)) history.replaceState(history.state, '', '#' + id);
  }

  function openPanel(id: string, action?: Task) {
    if (action) setTask(action);
    select(id);
    requestAnimationFrame(() => {
      const panel = section.current?.querySelector<HTMLElement>('[role=tabpanel][data-state=active]');
      panel?.focus({ preventScroll: true });
      panel?.scrollIntoView({ block: 'nearest' });
    });
  }

  const poll = polls[current];
  const vote = votes[current];
  const match = vote === undefined ? undefined : poll.choices[vote];
  const results = tally(poll, vote);
  const channel = channels[topic];
  const draft = drafts[channel.tag] ?? channel.draft;
  const active = demos.find(d => d.id === tab)!;
  const posts = channelPosts.filter(post => (onlySaved ? saved.includes(post.id) : post.tag === channel.tag));

  return (
    <Tabs.Root
      className="lab"
      value={tab}
      onValueChange={select}
      ref={section}
      orientation={vertical ? 'vertical' : 'horizontal'}
    >
      {demos.map(d => (
        <span id={d.id} key={d.id} className="lab-anchor" aria-hidden="true" />
      ))}
      <div className="lab-menu">
        <h2 id="playground-title" className="section-heading">
          Play with MDT
        </h2>
        <Tabs.List aria-label="Interactive examples">
          {demos.map(d => (
            <Tabs.Trigger key={d.id} value={d.id} aria-label={d.title}>
              <svg
                aria-hidden="true"
                width="23"
                height="23"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <path d={d.icon} />
              </svg>
              <span>
                <strong>{d.title}</strong>
                <span>{d.description}</span>
              </span>
            </Tabs.Trigger>
          ))}
        </Tabs.List>
        <p>Sample data only. Nothing is published or sent to an AI model.</p>
      </div>
      <div className="lab-window">
        <div className="lab-bar">
          <span>{active.heading}</span>
          <button type="button" className="lab-link" aria-haspopup="dialog" data-tour-start={active.scene}>
            Screenshot <span aria-hidden="true">↗</span>
          </button>
        </div>
        <Tabs.Content value="questions">
          <div className="lab-question">
            <h3 id="question" aria-live="polite">
              {poll.prompt}
            </h3>
            <div className="lab-choices" role="group" aria-labelledby="question">
              {poll.choices.map(([label], i) => (
                <button
                  key={i}
                  type="button"
                  aria-pressed={vote === i}
                  onClick={() => setVotes({ ...votes, [current]: i })}
                >
                  <span className="lab-fill" style={{ width: match ? results.percentages[i] + '%' : 0 }} />
                  <span className="lab-check" aria-hidden="true">
                    {vote === i && '✓'}
                  </span>
                  {label}
                  {match && <b>{results.percentages[i]}%</b>}
                </button>
              ))}
            </div>
            <div className="lab-result" role="status">
              {match ? (
                <>
                  <Avatar person={match[2]} />
                  <div>
                    <strong>{match[2]} picked this too</strong>
                    <p>“{match[3]}”</p>
                  </div>
                </>
              ) : (
                <>
                  <div className="lab-faces">
                    {poll.choices.map(([, , person]) => (
                      <Avatar person={person} key={person} />
                    ))}
                  </div>
                  <span>Pick an answer to reveal {results.total} sample votes.</span>
                </>
              )}
            </div>
          </div>
          <div className={'lab-bottom' + (match ? ' lab-voted' : '')}>
            <Copy key={current} value={poll.prompt} label="Copy question" />
            {match && (
              <button type="button" className="lab-link" onClick={() => openPanel('vibe', 'Chart a poll')}>
                Chart in Vibe
              </button>
            )}
            <button
              type="button"
              className="lab-primary"
              onClick={() => setCurrent((current + 1) % polls.length)}
            >
              Next question <span aria-hidden="true">→</span>
            </button>
          </div>
        </Tabs.Content>

        <Tabs.Content value="channels">
          <div className="lab-chips" role="group" aria-label="Browse channels">
            {channels.map((item, i) => (
              <button
                type="button"
                key={item.tag}
                aria-pressed={!onlySaved && topic === i}
                onClick={() => {
                  setTopic(i);
                  setOnlySaved(false);
                }}
              >
                #{item.tag}
              </button>
            ))}
            <button type="button" aria-pressed={onlySaved} onClick={() => setOnlySaved(!onlySaved)}>
              Saved ({saved.length})
            </button>
          </div>
          <div className="lab-feed" aria-label="Sample posts" role="region">
            {posts.map(post => {
              const marked = saved.includes(post.id);
              return (
                <article key={post.id}>
                  <Avatar person={post.author} />
                  <div>
                    <strong>{people[post.author].name}</strong> <small>#{post.tag}</small>
                    <p>{post.text}</p>
                    {post.music && <MusicBox />}
                  </div>
                  <button
                    type="button"
                    className="lab-mark"
                    aria-label={'Save ' + post.author + '’s post in #' + post.tag}
                    aria-pressed={marked}
                    onClick={() => setSaved(marked ? saved.filter(id => id !== post.id) : [...saved, post.id])}
                  >
                    <svg
                      aria-hidden="true"
                      width="18"
                      height="18"
                      viewBox="0 0 24 24"
                      stroke="currentColor"
                      strokeWidth="1.7"
                      strokeLinejoin="round"
                      fill={marked ? 'currentColor' : 'none'}
                    >
                      <path d="M5 4q0-2 2-2h10q2 0 2 2v18l-7-5-7 5z" />
                    </svg>
                  </button>
                </article>
              );
            })}
            {!posts.length && <p className="lab-empty">Tap the bookmark on a post to save it here.</p>}
          </div>
          <div className="lab-bottom">
            {onlySaved ? (
              <button type="button" className="lab-link" onClick={() => setOnlySaved(false)}>
                ← Back to #{channel.tag}
              </button>
            ) : (
              <>
                <span>
                  #{channel.owner}/o/{channel.tag}
                </span>
                <button type="button" className="lab-primary" onClick={() => openPanel('vibe', 'Catch up')}>
                  Catch up in Vibe <span aria-hidden="true">→</span>
                </button>
              </>
            )}
          </div>
        </Tabs.Content>

        <Tabs.Content value="vibe">
          <div className="lab-chips" role="group" aria-label="Choose a Vibe example">
            {tasks.map(item => (
              <button type="button" key={item} aria-pressed={task === item} onClick={() => setTask(item)}>
                {item}
              </button>
            ))}
          </div>
          <div className="lab-chat" aria-live="polite">
            <p className="lab-prompt">
              {task === 'Catch up'
                ? 'What did I miss in #' + channel.tag + '?'
                : task === 'Chart a poll'
                  ? 'Turn this poll into a chart I can explore.'
                  : 'Help me reply to #' + channel.tag + '.'}
            </p>
            {task === 'Catch up' ? (
              <>
                <p>{channel.recap}</p>
                <details className="lab-sources">
                  <summary>
                    <span className="lab-faces">
                      {channel.posts.map(p => (
                        <Avatar key={p.author} person={p.author} />
                      ))}
                    </span>
                    {channel.posts.length} posts in #{channel.tag}
                  </summary>
                  {channel.posts.map(p => (
                    <p key={p.author}>
                      <strong>{p.author}</strong> {p.text}
                    </p>
                  ))}
                </details>
              </>
            ) : task === 'Draft a reply' ? (
              <label>
                Editable draft
                <textarea
                  value={draft}
                  rows={3}
                  onChange={e => setDrafts({ ...drafts, [channel.tag]: e.target.value })}
                />
              </label>
            ) : (
              <PollView poll={poll} results={results} />
            )}
          </div>
          <div className="lab-bottom">
            {task === 'Chart a poll' ? (
              <button type="button" className="lab-link" onClick={() => openPanel('questions')}>
                <span aria-hidden="true">← </span>Back to poll
              </button>
            ) : (
              <button
                type="button"
                className="lab-link"
                onClick={() => {
                  setOnlySaved(false);
                  openPanel('channels');
                }}
              >
                <span aria-hidden="true">← </span>View #{channel.tag}
              </button>
            )}
            {task === 'Draft a reply' ? (
              <Copy key={draft} value={draft} label="Copy draft" />
            ) : task === 'Catch up' ? (
              <button type="button" className="lab-primary" onClick={() => setTask('Draft a reply')}>
                Draft a reply <span aria-hidden="true">→</span>
              </button>
            ) : (
              <button
                type="button"
                className="lab-link"
                onClick={() => setCurrent((current + 1) % polls.length)}
              >
                Next poll →
              </button>
            )}
          </div>
        </Tabs.Content>
      </div>
    </Tabs.Root>
  );
}
