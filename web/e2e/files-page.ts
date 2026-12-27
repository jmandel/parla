// Gives a test page the functions of src/files.
import * as files from "../src/files";
import { directoryFolder } from "../src/files/disk";

Object.assign(globalThis, { files, directoryFolder });
