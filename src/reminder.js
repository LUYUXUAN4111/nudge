import { mount } from 'svelte'
import './app.css'
import Reminder from './Reminder.svelte'

export default mount(Reminder, { target: document.getElementById('app') })
