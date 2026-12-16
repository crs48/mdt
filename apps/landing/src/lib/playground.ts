// Portable sample data for the landing page. Nothing is sent to a peer or a model.
export const people = {
  Mira: { name: 'Mira Chen', color: '#94ebd2', base: '#1d4b4b' },
  Noa: { name: 'Noa Rivera', color: '#accaff', base: '#253a65' },
  Rae: { name: 'Rae Morgan', color: '#ffe1a8', base: '#564925' },
};
export type Person = keyof typeof people;

type Choice = [label: string, votes: number, friend: Person, comment: string];
type Poll = { prompt: string; choices: Choice[] };

export const polls: Poll[] = [
  {
    prompt: 'Which club would you actually show up for?',
    choices: [
      ['Midnight Pancake Society', 4, 'Noa', 'I have a waffle iron. Is that going to be a problem?'],
      ['Bad Drawings of Good Dogs', 3, 'Mira', 'My dog has agreed to sit for us. Briefly.'],
      ['Field Trips for Grown-Ups', 2, 'Rae', 'First stop, the place where they make traffic cones.'],
    ],
  },
  {
    prompt: 'What makes a perfect Sunday?',
    choices: [
      ['A long walk', 3, 'Mira', 'Especially if someone else knows the way home.'],
      ['A crowded table', 2, 'Rae', 'One more chair. We can make it work.'],
      ['A quiet morning', 4, 'Noa', 'I like to be the only person awake for a little while.'],
    ],
  },
  {
    prompt: 'What ordinary thing belongs in a museum?',
    choices: [
      [
        'A pocket full of sea glass',
        2,
        'Rae',
        'I want to see it sorted by the age of the person who found it.',
      ],
      ['A very old shopping list', 3, 'Noa', 'My grandma always put a little star next to ice cream.'],
      ['The family junk drawer', 4, 'Mira', 'Can we leave it open so people can try the keys?'],
    ],
  },
  {
    prompt: 'Which tiny tradition should we start?',
    choices: [
      ['Birthday pie at sunrise', 2, 'Mira', 'It works because everyone still has their pajamas on.'],
      ['Mail each other a leaf', 4, 'Noa', 'You have no idea how good the maples are this year.'],
      ['Annual photo in the same booth', 3, 'Rae', 'Same bad lighting every year, please.'],
    ],
  },
  {
    prompt: 'You get to hear one sound from childhood. Which one?',
    choices: [
      ['The front door opening', 3, 'Rae', 'I could tell who it was by the keys.'],
      ['The ice cream truck', 5, 'Mira', 'For years I thought that song was written for our street.'],
      ['A dial-up modem', 1, 'Noa', 'The sound of a whole other world coming online.'],
    ],
  },
  {
    prompt: 'Which extremely minor superpower would you take?',
    choices: [
      ['Find the sunny bench', 3, 'Noa', 'My lunch break just got a lot better.'],
      ['Pick a perfect avocado', 4, 'Rae', 'I would like to be useful at parties.'],
      ['Know every cat’s name', 2, 'Mira', 'Including the one they call themselves.'],
    ],
  },
];

export function tally(poll: Poll, vote?: number) {
  const counts = poll.choices.map(([, n], i) => n + Number(i === vote));
  const total = counts.reduce((sum, n) => sum + n, 0);
  return { counts, total, percentages: counts.map(n => Math.round((n * 100) / total)) };
}

type Post = { author: Person; text: string; music?: boolean };
type Channel = { tag: string; owner: string; posts: Post[]; recap: string; draft: string };

export const channels: Channel[] = [
  {
    tag: 'sound',
    owner: 'mira.art',
    posts: [
      {
        author: 'Mira',
        text: 'I made a tiny music box out of the four notes my washing machine sings.',
        music: true,
      },
      {
        author: 'Rae',
        text: 'Kitchen orchestra rehearsal at my place on Friday at 7. Still missing a drummer.',
      },
    ],
    recap:
      'Mira turned her washing machine jingle into a music box. Rae needs a drummer for Friday’s kitchen orchestra rehearsal at 7.',
    draft: 'I can do Friday at 7. Does a wooden spoon and a stack of pots count as a drum kit?',
  },
  {
    tag: 'walks',
    owner: 'noa.city',
    posts: [
      {
        author: 'Noa',
        text: 'Saturday at 9 by the clock tower. This week we’re letting a coin decide every turn.',
      },
      { author: 'Mira', text: 'I’ll bring a thermos of coffee. Can someone pack a few extra mugs?' },
    ],
    recap:
      'Meet at the clock tower Saturday at 9 for a walk guided by coin flips. Mira has coffee covered. The group needs mugs.',
    draft: 'I’ll bring four camping mugs and a very indecisive quarter. See you at the clock tower!',
  },
  {
    tag: 'zines',
    owner: 'rae.press',
    posts: [
      {
        author: 'Rae',
        text: 'Making a pocket guide to the best places in town to have a good cry. Send me your favorite bench by Sunday.',
      },
      {
        author: 'Noa',
        text: 'The one behind the planetarium. Nobody walks past, and you can see all the way down to the river.',
      },
    ],
    recap:
      'Rae is collecting quiet benches for a pocket guide by Sunday. Noa recommends the one behind the planetarium for its river view.',
    draft:
      'There’s a bench under the fig tree behind the library. Great shade, very discreet pigeons. Want a little sketch of it?',
  },
];

export const channelPosts = channels.flatMap(({ tag, posts }) =>
  posts.map(post => ({ ...post, tag, id: tag + '-' + post.author })),
);
