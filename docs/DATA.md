# Every kind of data, and how it is looked at

Written on 1 January 2027, when the owner asked for all kinds of data and not only tables. What is built is marked in the last table. The decision is D72.

## One rule

Nobody can look at 41,200 pictures or 83 million letters one after the other. So for all of them:

1. **From far away one sees a summary of everything**, and it leaves out nothing that stands out: the highest and lowest value and not every hundredth, the wrong ones first.
2. **Coming closer shows the thing itself**, down to the single picture, value, letter or line.
3. **Only what shows is read and drawn.** What needs all of the data says before how much that is.

Formats that count places differ, and the screen always counts from 1: BED counts from 0, while GFF, VCF and SAM count from 1.

## One screen

Looking closer turns the board towards the data. The cards make room, and each side keeps one job:

| Place | Job | Pictures | Sound | DNA |
|---|---|---|---|---|
| Top | the pipe: the steps before and after. What is picked stays picked in the next one | | | |
| Middle | the data | the wall | the signal | the letters |
| Left | what is in it, in groups | labels | recordings | chromosomes |
| Below | all of it as one strip, with a box around what shows | how sure the model is | the whole hour | the whole chromosome |
| Right | the one thing that is picked, with its row, next to its code and settings | the picture | the mark | the place |

## Eight shapes

Every format on the list below is one of these. A new format needs a reader and no new screen.

| Shape | One moves | For |
|---|---|---|
| **Table** | down and right | rows and columns. The app had this first |
| **Wall** | through many things, larger and smaller | pictures, files, pages, frames, small shapes |
| **Strip** | along one line, closer and further away | anything measured one after the other |
| **Letters** | along one line of letters, with rows below it | DNA, RNA, proteins |
| **Lines** | down through text | logs, texts, code |
| **Tree** | into branches | JSON, XML, settings, folders |
| **Plane** | in two directions, closer and further away | huge pictures, maps, matrices, one slice of a scan |
| **Space** | around it | molecules, scans of rooms, shapes |

Charts with a fixed form, such as networks, trees of a model or flows of money, are the ready-made parts (D52) and stay cards.

## The list

"Own" means that our own code can read it. "Package" means that it needs one, which the owner decides. "Step" means that a step turns it into something else first, because a good program for that exists.

| Data | What people want to see | Shape | Formats: own | Formats: package or step |
|---|---|---|---|---|
| Tables | rows, spread and gaps of each column | Table | CSV, Parquet | Excel, SQLite: step |
| Time series, prices, sensors | course, breaks, gaps, several beside each other | Strip | a table with a column of numbers | |
| Events and intervals | when, how long, how dense | Strip | a table with a start and an end | |
| Sound, speech | loudness, pitch, marks, listening | Strip | WAV | MP3, FLAC, OGG, and playing it: package |
| Heart, brain, movement | many channels at the same moment | Strip | EDF, tables | |
| Vibration, radio, seismic | pitches over time | Strip | WAV, NPY | SEG-Y: step |
| Spectra of light, mass, magnets | peaks and which substance they mean | Strip | tables, MGF | mzML: step |
| Photos, products, defects | groups, mistakes, what looks odd | Wall | PNG, JPEG, GIF, WebP | HEIC, RAW, TIFF: step |
| Boxes, outlines and points on pictures | what a model found, beside the truth | Wall, one picture | the parts `annotated_image` and `image_measurements` | |
| Huge pictures: tissue, satellites, plans | all of it, then one spot | Plane | | SVS, GeoTIFF: step. An ordinary PNG or JPEG cannot be read in parts, so one above 60 million points needs a step that cuts it into tiles |
| Scans of bodies and materials | slices, from three sides | Plane with depth | NPY, NIfTI | DICOM: step |
| Video | the frames as a wall, a place in time | Wall with Strip | a folder of frames | MP4: step |
| Maps: places, routes, areas | where, how many, how dense | Plane | a table with latitude and longitude, GeoJSON | tiles of streets: not, they come from the internet |
| Matrices, tensors, attention | patterns, blocks, outliers | Plane | NPY, tables | |
| Embeddings | what lies close together, with its picture | Plane | a table with two columns | |
| DNA, RNA | letters, how sure, differences, genes | Letters | FASTA, FASTQ, SAM, GFF, BED, VCF | BAM, CRAM: step |
| Proteins | letters, what stayed the same between species | Letters | FASTA, aligned FASTA | |
| Molecules | shape, pockets, what lies near | Space | mmCIF, PDB, XYZ | |
| Scans of rooms, robots, terrain | all around, distances | Space | PLY, XYZ | LAS, E57: step |
| Shapes to build or print | the form, its size | Space | STL, OBJ | STEP: step |
| Cells one by one | groups of cells, which genes | Plane, Table | tables | H5AD: step |
| Texts, reviews, papers | reading, marks, what repeats | Lines | TXT, Markdown | PDF, Word: step |
| Logs | errors, when they began, what repeats | Lines | any text | |
| Chats, transcripts | who said what, when | Lines | tables, JSON lines | |
| JSON, settings | which fields, how often, what is missing | Tree | JSON, JSON lines | YAML, TOML, XML: later |
| Folders and archives | what is in there, what is large | Wall, Tree | folders | ZIP: step |
| Networks | who is connected | a part | `network_graph` | |
| Models | what it learned, where it fails | a part | the parts of D52 | weights: a matrix |
| Pages and documents | the page as it is | a page | HTML, cleaned (D32) | PDF: step |
| Measurements of labs, climate, astronomy | as Strip, Plane or Table, by what is in them | any | | HDF5, NetCDF, Zarr, Arrow, WFDB, Shapefile: step, later |
| Anything packed as `.gz` | what is in it | as that | | gzip: first of the packages to decide, because most files of DNA come like that |
| Something unknown | what it begins with, how large it is | Lines | the first bytes as numbers and letters | |

## What is built

| Shape | First version | Not yet |
|---|---|---|
| **Table** | every table, with the spread and the gaps of each column, and a click on a frequent value to see only its rows. One that names files also shows as these files | a click on a bar as a filter |
| **Wall** | folders with pictures, in groups, with the mistakes of a model first | pages, frames and small shapes as tiles, picking several |
| **Strip** | WAV, EDF and EDF+, NPY with one direction or a few channels, pitches over time | playing it, MP3 and FLAC, strips out of tables |
| **Letters** | FASTA, also aligned, FASTQ, SAM, VCF, GFF, GTF and BED. Files of other steps lie on the same sequence | BAM and CRAM, `.gz` |
| **Lines** | any text, with levels and repeating lines of a log | marks of a model in a text, chats |
| **Tree** | JSON, one value in each line, and several behind each other | YAML, TOML, XML |
| **Plane** | NPY and NIfTI, any two directions, the numbers themselves from near | huge pictures, maps, embeddings, matrices out of tables, `.nii.gz` |
| **Space** | mmCIF, PDB, XYZ, PLY, STL and OBJ, with distances and cuts. Proteins and DNA as ribbons | the surface of a molecule, two structures over each other, faces that cross each other |
| Something unknown | its first bytes | |
