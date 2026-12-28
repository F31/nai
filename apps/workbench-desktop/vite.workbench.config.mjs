import {fileURLToPath} from 'node:url';
export default {root:fileURLToPath(new URL('./',import.meta.url)),resolve:{dedupe:['react','react-dom']},build:{outDir:'../../target-windows/workbench-ui',emptyOutDir:true,rollupOptions:{input:fileURLToPath(new URL('./workbench.html',import.meta.url))}}};
