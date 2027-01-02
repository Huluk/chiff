# Credits

Recordings and scores that values in chiff were fitted to.

All that `chiff::arrange` was fitted to is CC0 or in the public domain, so the
notes and chords it finds need no credit. The instrument that plays them may:
see its entry.

- Harp and folk harp (`crates/chiff/src/instrument/harp/strings.rs`): every
  string, its partials' pitches, losses, levels and phases, measured in chiff.
  The recordings themselves are not part of chiff. The board that rings with the
  pluck has the resonances of the piano's.
  - The folk harp, and how much plucks differ on both: on Etherealwinds Harp II:
    Community Edition, Versilian Studios LLC, CC BY 4.0,
    <https://versilian-studios.com/etherealwinds-harp/>, as converted to FLAC and
    retuned a little by Floe, <https://github.com/floe-audio/Harp>. Changed here:
    two plucks of each string averaged, and each string drawn half way to its
    neighbours.
  - The concert harp: on that of the Versilian Community Sample Library,
    Versilian Studios LLC, CC0, <https://github.com/sgossner/VCSL>, drawn half way
    to the neighbours too.
  - What an emphasis changes on both: on the medium and strong plucks of both.
- Release of both harps (`crates/chiff/src/instrument/harp/mod.rs`): how fast
  strings stopped by the hand fall, measured in chiff on the recordings of
  HARPSET, Lucía Mena García (2026), CC BY 4.0,
  <https://doi.org/10.5281/zenodo.18282225>. The recordings are not part of
  chiff.
- Rooms (`crates/chiff/src/timeline/room/recorded.rs`): how long each rings by
  octave, measured in chiff (`tuning/rooms/`). The recordings are not part of
  chiff.
  - The small room: on Empty Apartment Room IR Reverb, djericmark, CC0,
    <https://freesound.org/s/731469/>.
  - The hall: on the concert hall of the Helsinki Conservatory in Kajahdus,
    impulse responses, lehtoroni, CC0, <https://github.com/lehtoroni/kajahdus>.
  - The church: on Kalvträsk church, impulse responses, Lars Palo (2012), public
    domain, <https://familjenpalo.se/vpo/ir-recordings/>.
- Flute (`crates/chiff/src/instrument/flute/`): the harmonics, attacks,
  delays of the overtones, vibrato, fast flutter and breath of the bass,
  alto and concert flute, fitted in Tontreffer to the University of Iowa
  Musical Instrument Samples, Lawrence Fritts, Electronic Music Studios,
  University of Iowa, free to use without restrictions,
  <https://theremin.music.uiowa.edu/MIS.html>; the piccolo's harmonics to
  good-sounds, Oriol Romani Picas and others, Music Technology Group,
  Universitat Pompeu Fabra (2015), CC BY 4.0,
  <https://zenodo.org/records/4588740>; the piccolo's vibrato depth and
  rate to VSCO 2 Community Edition, Versilian Studios, Sam Gossner, CC0,
  <https://github.com/sgossner/VSCO-2-CE>; the attacks of tongued notes and
  the crossfades of slurred ones to URMP (CC0) and the AMT
  flute set, J. Agullo Cantos, Zenodo doi 10.5281/zenodo.1408985,
  CC BY 4.0. What emphasis changes is fitted in chiff (`tuning/flute/`) to
  the same University of Iowa recordings.
- Clarinet (`crates/chiff/src/instrument/clarinet/`), fitted in
  Tontreffer:
  - the harmonics, attacks, the build-up of the partials and the breath
    of the B♭ and the bass clarinet, those of the bass clarinet alone above
    G♯2 and what emphasis changes in chiff, to the University of Iowa
    Musical Instrument Samples, Lawrence Fritts, Electronic Music Studios,
    University of Iowa, free to use without restrictions,
    <https://theremin.music.uiowa.edu/MIS.html>;
  - the attacks of tongued notes to TinySOL, Carmine-Emanuele
    Cella, Daniele Ghisi, Vincent Lostanlen, Fabien Lévy, Joshua
    Fineberg, Yan Maresz, IRCAM (2020), CC BY 4.0,
    <https://zenodo.org/records/3632193>, and to VSCO 2 Community
    Edition, clarinet, Versilian Studios LLC, CC0,
    <https://github.com/sgossner/VSCO-2-CE>;
  - the attacks of tongued notes and the crossfades of slurred ones
    to ChoraleBricks: A Modular Multitrack Dataset for Wind Music
    Research, Stefan Balke, Axel Berndt, Meinard Müller (2026), CC BY
    4.0, <https://zenodo.org/records/20849469>, and to URMP, the
    University of Rochester Multi-Modal Music Performance Dataset,
    Bochen Li, Xinzhao Liu, Karthik Dinesh, Zhiyao Duan, Gaurav Sharma
    (2019), CC0, <https://zenodo.org/records/5034983>.
  The values were fitted to these recordings; the recordings themselves
  are not part of chiff.
- Cello (`crates/chiff/src/instrument/cello/`), fitted in chiff
  (`tuning/cello/`):
  - the strings to the University of Iowa Musical Instrument Samples, Lawrence Fritts, Electronic Music Studios,
    University of Iowa, free to use without restrictions,
    <https://theremin.music.uiowa.edu/MIS.html>;
  - the resonances of the wood and, by hand, how the bow and the hand move, to
    URMP, the University of Rochester Multi-Modal Music Performance Dataset, Bochen
    Li, Xinzhao Liu, Karthik Dinesh, Zhiyao Duan, Gaurav Sharma (2019), CC0,
    <https://zenodo.org/records/5034983>;
  - the plucked strings, what rings with them and what emphasis changes
    (`tuning/cello-pizzicato/`), to the University of Iowa Musical Instrument Samples,
    as above, and their wood to that of the bowed cello, so to URMP.
  The values were fitted to these recordings; the recordings themselves
  are not part of chiff.
- Piano (`crates/chiff/src/instrument/piano/`):
  - the levels and the decay of the partials, and what emphasis changes,
    fitted in chiff to four grands: the Steinway B of the University of
    Iowa Musical Instrument Samples, Lawrence Fritts, Electronic Music
    Studios, University of Iowa, free to use without restrictions,
    <https://theremin.music.uiowa.edu/MISpiano.html>; the Steinway B and
    the Kawai of the Versilian Community Sample Library, Versilian
    Studios LLC, CC0, <https://github.com/sgossner/VCSL>; the Yamaha C5
    of the Salamander Grand Piano, version 3, Alexander Holm, CC BY 3.0,
    <https://github.com/sfzinstruments/SalamanderGrandPiano>;
  - the pedal, fitted in chiff to the Steinway B of the Versilian
    Community Sample Library, as above;
  - the half pedal, fitted in chiff to the Dataset for Analysing Effects of Piano
    Pedalling Techniques, Beici Liang (2017), CC BY 4.0,
    <https://zenodo.org/records/3242149>;
  - the damping of the strings let go, the highest key with a damper and
    the noise of the action falling back, fitted in chiff to the releases
    of its Steinway B, its Kawai grand and (the noise alone) its Knight
    upright;
  - the swell and the knock of the action, fitted in Tontreffer to the
    Steinway B of the University of Iowa, as above;
  - the resonances of the case, those of the upright below, their level and
    fall set in chiff after the four grands.
  The values were fitted to these recordings; the recordings themselves
  are not part of chiff.
- Upright piano (`crates/chiff/src/instrument/piano/upright.rs`, `kinds.rs`,
  `case.rs`): the levels and the decay of the partials, how they change with
  emphasis, the strings' inharmonicity, the resonances of the case and the
  knock of the action, fitted in chiff to three uprights: the Meta Piano
  of Meta Open Sound, Meta Platforms (2026), CC0,
  <https://github.com/facebookincubator/Meta-open-sound>; the Knight and the
  Yamaha of the Versilian Community Sample Library, Versilian Studios LLC,
  CC0, <https://github.com/sgossner/VCSL>. The values were fitted to these
  recordings; the recordings themselves are not part of chiff.
- Hands (`crates/chiff/src/plan/hands.rs`): what a pianist's hands pay for
  jumps, stretches, registers, holding and idling, fitted in chiff to the
  staves of the piano parts of the OpenScore Lieder Corpus, Mark Gotham,
  Peter Jonas and the OpenScore volunteers, CC0,
  <https://github.com/OpenScore/Lieder>.
- Improvised expression (`crates/chiff/src/improvise/expression.rs`): how much
  louder a singer's high notes are and how a sung phrase falls away, set in
  chiff after the singers together, none alone, of the Choral Singing
  Dataset, version 3, Helena Cuesta, Emilia Gómez, Agustín Martorell, Felipe
  Loáiciga (2018), CC BY 4.0, <https://zenodo.org/records/1286570>, and the
  Cantoría Dataset, Helena Cuesta, Emilia Gómez (2022), CC BY 4.0,
  <https://zenodo.org/records/5851070>.
- Guitar (`crates/chiff/src/instrument/guitar/`), fitted in chiff:
  - the flat-top's strings, body and attack, and what emphasis changes,
    to the Meta Steel Guitar of Meta Open Sound, Meta Platforms (2026),
    CC0, <https://github.com/facebookincubator/Meta-open-sound>;
  - the archtop's strings and body, and how strings are let go,
    to Shinyguitar, Karoryfer Samples, CC0,
    <https://github.com/sfzinstruments/karoryfer.shinyguitar>;
  - the classical guitar's strings, body and attack to the Meta Nylon
    Guitar of Meta Open Sound, CC0, as above; its strings' losses and body
    also to the guitar of the University of Iowa Musical Instrument
    Samples, Lawrence Fritts, Electronic Music Studios, University of
    Iowa, free to use without restrictions,
    <https://theremin.music.uiowa.edu/MIS.html>;
  - the classical body's lowest resonances also to the Archive for the
    acoustical documentation of classical Spanish guitars, flamenco
    guitars and romantic guitars, Robert Mores (2021), CC BY 4.0,
    <https://zenodo.org/records/4604577>;
  - the strums' timing and unevenness to GuitarSet, Qingyang Xi, Rachel
    Bittner, Johan Pauwels, Xuzhou Ye, Juan Pablo Bello (2018),
    CC BY 4.0, <https://zenodo.org/records/3371780>, and to chords
    strummed with a metal pick: Acoustic Guitar and Acoustic Guitar 2 by
    NoiseCollector, Freesound, CC BY 3.0,
    <https://freesound.org/people/NoiseCollector/packs/647/>,
    <https://freesound.org/people/NoiseCollector/packs/3715/>;
  - its hammer-ons to those of four steel-string guitars in AG-PT-set,
    Domenico Stefani, Luca Turchet (2023), CC BY 4.0,
    <https://zenodo.org/records/10159492>; its pull-offs, and how a slur
    changes with its interval, to the electric guitar of EG-IPT, Marco
    Fiorini, Nicolas Brochec, Joakim Borg, Riccardo Pasini (2025),
    CC BY 4.0, <https://zenodo.org/records/15205644>;
  - its palm mutes to those of seven steel-string guitars in AG-PT-set, as
    above.
  The values were fitted to these recordings; the recordings themselves
  are not part of chiff.
- Claves (`crates/chiff/src/instrument/claves/`): the partials and the
  band and decay of the sticks' noise, fitted in Tontreffer to the first
  50 ms of Claves1_Hit_v2_rr1_Mid.wav of the Versilian Community Sample
  Library, Versilian Studios LLC, CC0, <https://github.com/sgossner/VCSL>.
- Harpsichord (`crates/chiff/src/instrument/harpsichord/`):
  - where the quills of each stop pluck, how much the pads of the lute
    stop damp and the levels of the stops, fitted in chiff to the English,
    Flemish and Italian harpsichords of the Versilian Community Sample
    Library, Versilian Studios LLC, CC0,
    <https://github.com/sgossner/VCSL>; to the Single-Manual Harpsichord,
    Thomas Barton, 1709. Sound library, Martin Parker, Callum Campbell,
    Jenny Nex, University of Edinburgh (2026), doi 10.7488/ds/8088,
    CC BY 4.0, <https://datashare.ed.ac.uk/handle/10283/9168>; and to the
    Double-Manual Harpsichord, Luigi Baillon, 1755. Sound Library, Martin Parker, Jenny Nex, University of Edinburgh, doi 10.7488/ds/8091, CC BY 4.0, <https://datashare.ed.ac.uk/handle/10283/9171>;
  - the decay of the partials, the swell and the level of the thud of key
    and jack, fitted in Tontreffer to the French, Flemish and an unnamed harpsichord
    of the Versilian Community Sample Library, as above;
  - the damping of the strings let go and the noise of the jacks falling
    back, fitted in chiff to the releases of its French, unnamed, Italian
    and English harpsichords;
  - how fast the thud fades, fitted in chiff to its Italian harpsichord.
  The values were fitted to these recordings; the recordings themselves
  are not part of chiff.
- Voice (`crates/chiff/src/instrument/voice/`), fitted in Tontreffer to
  groups of singers, none to one alone:
  - the formants, bandwidths, vocal-fold pulse, tilt and breath of the
    man's and the woman's voice, their high notes and high band, and the
    sung onset's approach, how the voice wavers, its vibrato and how far
    personas differ to VocalSet, Julia Wilkins, Prem Seetharaman,
    Alison Wahl, Bryan Pardo (2018), CC BY 4.0,
    <https://zenodo.org/records/1442513>;
  - the pulse and tilt, and how the formants of voice types differ, also
    to the Choral Singing Dataset, version 3,
    Helena Cuesta, Emilia Gómez, Agustín Martorell, Felipe Loáiciga
    (2018), CC BY 4.0, <https://zenodo.org/records/1286570>, and the
    Cantoría Dataset, Helena Cuesta, Emilia Gómez (2022), CC BY 4.0,
    <https://zenodo.org/records/5851070>;
  - the classical vowels also to the Voice quality database: VQS –
    classical singers (KUG-VQS), Manuel Brandner, Institute of Electronic
    Music and Acoustics, University of Music and Performing Arts Graz
    (2023), Public Domain Mark 1.0, <https://phaidra.kug.ac.at/o:126552>;
  - how a line dies away at its end is compared with VocalSet, as above;
  - the glides between the notes of a run (80 ms) to Annotated-VocalSet,
    Behnam Faghih, Joseph Timoney (2022), CC BY 4.0,
    <https://zenodo.org/records/7061507>, and vocadito, Rachel Bittner,
    Katherine Pasalo, Juan José Bosch, Gabriel Meseguer-Brocal, David
    Rubinstein (2021), CC BY 4.0, <https://zenodo.org/records/5578807>.
  The hum's antiformant follows Fujimura (1962), the nasal murmur
  measured on men. The values were fitted to these recordings; the
  recordings themselves are not part of chiff.
- Chords and key found (`crates/chiff/src/arrange/chord_tables.rs`): which
  chords go with a melody and follow each other, and which notes a key has,
  fitted in chiff (`tuning/chords`) to songs of the OpenScore Lieder Corpus,
  Mark Gotham, Peter Jonas and the OpenScore volunteers, CC0,
  <https://github.com/OpenScore/Lieder>, and of the Public Domain Song
  Anthology, David Berger and Chuck Israels (2020), CC0,
  <https://doi.org/10.18130/V3/C4RD06>.
- Improvised right hand (`crates/chiff/src/arrange/right_hand.rs`): how many notes go under one of
  the melody, and which, fitted in chiff to the songs of the OpenScore Lieder
  Corpus, as above.
- Voices of a hymn (`crates/chiff/src/arrange/voices.rs`): how the bass, the tenor and the alto move,
  fitted in chiff to the hymns of the Open Hymnal Project, Brian J. Dumont,
  public domain, <http://openhymnal.org/>, as copied at
  <https://github.com/mzealey/openhymnal>.
- Moving voice of the right hand (`crates/chiff/src/arrange/right_tables.rs`): its motifs, distances
  and moves are counted in chiff (`tuning/right-hand`) in the altos of ten preludes of J. S. Bach's
  Orgelbüchlein (BWV 599, 601, 602, 604, 605, 606, 609, 610, 636 and 643) as typeset by Urs Metzger
  and Pierre Pouillon for the Mutopia Project, public domain, <https://www.mutopiaproject.org>.
- Moving bass (`crates/chiff/src/arrange/bass.rs`): how a left hand moves on the harpsichord, fitted
  in chiff to pieces by C. P. E. and J. S. Bach, Froberger, Handel, Haydn,
  Rameau and D. Scarlatti as typeset by the volunteers of the Mutopia Project,
  CC0, <https://www.mutopiaproject.org>.
- Improvised ornaments (`crates/chiff/src/arrange/ornaments.rs`): on which notes trills and mordents
  are written, fitted in chiff to 18th-century pieces, most of them by J. S.
  Bach, Mozart, Telemann, Muffat and Vivaldi, as typeset by the volunteers of
  the Mutopia Project, CC0, <https://www.mutopiaproject.org>.
- Galant ornaments (`crates/chiff/src/arrange/galant.rs`,
  `crates/chiff/src/plan/ornaments.rs`): which ornament goes where, and how a closing
  trill is played, follow Johann Joachim Quantz, Essai d'une méthode pour apprendre à
  jouer de la flûte traversière, Berlin 1752, public domain,
  <https://archive.org/details/bub_gb_Du05AAAAIAAJ>. How the cello leans and how fast it
  trills follow Bernhard Romberg, A Complete Theoretical and Practical School for the
  Violoncello, 19th century, public domain,
  <https://archive.org/details/imslp-complete-theoretical-and-practical-school-for-the-violoncello-romberg-bern>.
- An organist's ornaments (`crates/chiff/src/arrange/organ.rs`). In a hymn they follow
  Jacob Adlung, Anleitung zu der musikalischen Gelahrtheit, Erfurt 1758,
  <https://archive.org/details/anleitungzudermu0000adlu>;
  Johann Samuel Petri, Anleitung zur praktischen Musik, Leipzig 1782,
  <https://archive.org/details/10527660bsb>; and
  Justin Heinrich Knecht, Vollständige Orgelschule, part 3, Leipzig 1795,
  <https://archive.org/details/10497383bsb>, all public domain. In a solo they, and how
  a run moves (`crates/chiff/src/arrange/solo_tables.rs`,
  `crates/chiff/src/plan/run_tables.rs`), are counted in chiff (`tuning/organ-solo`) in
  J. S. Bach's chorale prelude BWV 622 and D. Buxtehude's BuxWV 185, 208 and 209 as
  typeset by Pierre Pouillon and Dieter Leber for the Mutopia Project, public domain,
  <https://www.mutopiaproject.org>.
- A harpsichordist's ornaments (`crates/chiff/src/arrange/harpsichord.rs`,
  `crates/chiff/src/plan/ornaments.rs`): how each is played follows Carl Philipp
  Emanuel Bach, Versuch über die wahre Art das Clavier zu spielen, part 1, Berlin 1753, in
  the reprint of the edition of 1759 by Walter Niemann, Leipzig 1906,
  <https://archive.org/details/versuchberdiew00bach>, public domain, and François
  Couperin, L'art de toucher le clavecin, Paris 1716, in the edition named below. How often
  each comes where (`crates/chiff/src/arrange/harpsichord_tables.rs`) is fitted in chiff
  (`tuning/harpsichord-ornaments`) to the signs in scores typeset for the Mutopia Project,
  <https://www.mutopiaproject.org>, of which chiff's repository has single voices, without
  bar lines, slurs and fingerings:
  - Couperin, L'art de toucher le clavecin, typeset by Nicolas Sceaux
    (<http://nicolas.sceaux.free.fr>), CC BY 2.5,
    <https://creativecommons.org/licenses/by/2.5/>;
  - Jean-Philippe Rameau, Les tendres plaintes, Tambourin and Les sauvages, typeset by
    Ludovic Sardain, public domain;
  - Johann Sebastian Bach, French Suite 5, BWV 816, typeset by Joel Mayes, public domain.
- A harpist's ornaments (`crates/chiff/src/arrange/harp.rs`,
  `crates/chiff/src/plan/ornaments.rs`): which ornament goes where and how it is
  shaped follow the advice of the harpist Andrew Lawrence-King in his articles
  on Irish harp ornaments,
  <https://andrewlawrenceking.com/2013/09/02/the-shake-irish-harp-ornament-of-the-month-1/>,
  <https://andrewlawrenceking.com/2013/10/20/irish-harp-ornament-of-the-month-2-the-cadential-shake/>,
  <https://andrewlawrenceking.com/2014/04/08/irish-harp-ornament-of-the-month-4-striking-upwards/>,
  and on 18th-century ones,
  <https://andrewlawrenceking.com/2020/05/27/introduction-to-mid-18th-century-ornamentation/>.
  So does the left hand on strong and weak beats
  (`crates/chiff/src/arrange/open_chords.rs`), after his articles on
  playing early harps,
  <https://andrewlawrenceking.com/2014/09/13/in-memoriam-pat-obrien-introduction-to-italian-baroque-harp/>,
  <https://andrewlawrenceking.com/2014/08/30/precision-tuning-early-irish-harps/> and
  <https://andrewlawrenceking.com/2014/09/09/historical-technique-for-early-irish-harps/>.
  Chords that fall from the top are after Edward Bunting, The Ancient Music of
  Ireland (1840), as shown by Simon Chadwick,
  <https://www.earlygaelicharp.info/Irish_Terms/>. Only the ideas are used, none
  of the texts or recordings; the numbers were set in chiff by ear.
- Organ: the measured voices of its pipes and levels of its ranks are
  not in `chiff` but in `crates/chiff-organ` (data CC BY-SA 4.0); see
  its [credits](crates/chiff-organ/CREDITS.md). `chiff`'s organ model
  and its stops' layout are tuned by hand, not fitted to recordings.
