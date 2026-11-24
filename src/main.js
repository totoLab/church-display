import './theme.css';
import { mount } from 'svelte';
import Operator from './Operator.svelte';
import Output from './Output.svelte';
import Remote from './Remote.svelte';

const views = { '#/output': Output, '#/remote': Remote };
mount(views[location.hash] ?? Operator, { target: document.getElementById('app') });
